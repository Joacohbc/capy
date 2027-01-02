# Finds, packs and installs one agent conversation, and checks the agent itself. Runs on both
# machines as `sh -s -- <command> <args>`. Conversation files are copied as they are: their format
# is private to each agent and changes between versions.

die() { printf 'capy-move-to-machine: %s\n' "$*" >&2; exit 1; }
sum() { sha256sum < "$1" | cut -d ' ' -f 1; }
# The conversation $2 of agent $1 and, for Antigravity, what is still only in its write-ahead log $3.
sum_all() { if [ "$1" = agy ] && [ -s "$3" ]; then cat "$2" "$3" | sha256sum | cut -d ' ' -f 1; else sum "$2"; fi; }

# A non-login SSH session has a short PATH: look where user-level installers put binaries, then ask
# the login shell.
find_program() {
  for bin_dir in "$HOME/.local/bin" "$HOME/.cargo/bin" "$HOME/.bun/bin" "$HOME/.volta/bin" "$HOME/.opencode/bin" "$HOME/.npm-global/bin" \
    "$HOME/.local/share/pnpm" "$HOME/.local/share/pnpm/bin" /usr/local/bin "$HOME"/.nvm/versions/node/*/bin "$HOME"/.local/share/fnm/node-versions/*/installation/bin; do
    [ ! -d "$bin_dir" ] || PATH=$PATH:$bin_dir
  done
  export PATH
  BIN=$(command -v "$1" 2>/dev/null || :)
  if [ -z "$BIN" ]; then BIN=$(timeout 15 "${SHELL:-/bin/sh}" -lc "command -v $1" </dev/null 2>/dev/null | tail -n 1 || :); fi
  case $BIN in /*) ;; *) BIN= ;; esac
}

# Without its background service: starting that one can hang for 20 s, and it is not needed here.
# Versions without the option get the plain command. It only finds the sessions of the
# folder it runs in, which is WORKDIR.
opencode_run() {
  limit=$1; shift
  cd "${WORKDIR:-.}" || return 1
  if timeout 15 "$BIN" --help </dev/null 2>&1 | grep -q -e --standalone; then set -- "$@" --standalone; fi
  timeout "$limit" "$BIN" "$@" </dev/null 2>"${ERRORS:-/dev/null}"
}

signed_in() {
  case $1 in
    claude) set -- auth status ;;
    codex) set -- login status ;;
    agy) set -- login --status ;;
    # It succeeds without any account too.
    opencode) case $(opencode_run 15 auth list || echo 'No authenticated') in *'No authenticated'*) return 1 ;; *) return 0 ;; esac ;;
  esac
  # Through the login shell too: API keys usually live in its profile.
  timeout 20 "$BIN" "$@" </dev/null >/dev/null 2>&1 || timeout 20 "${SHELL:-/bin/sh}" -lc "'$BIN' $*" </dev/null >/dev/null 2>&1
}

cmd_probe() {
  agent=$1; dir=$2
  printf 'os=%s\narch=%s\nhome=%s\n' "$(uname -s)" "$(uname -m)" "$HOME"
  for tool in git tar sha256sum timeout; do command -v "$tool" >/dev/null 2>&1 || printf 'missing=%s\n' "$tool"; done
  printf 'git=%s\n' "$(git --version 2>/dev/null | sed 's/[^0-9]*\([0-9.]*\).*/\1/')"
  case $dir in '~') dir=$HOME ;; '~/'*) dir=$HOME/${dir#??} ;; esac
  while [ -n "$dir" ] && [ ! -e "$dir" ]; do dir=$(dirname "$dir"); done
  printf 'free_kb=%s\n' "$(df -Pk "$dir" 2>/dev/null | awk 'NR == 2 { print $4 }')"
  if [ -w "$dir" ]; then echo writable=yes; else echo writable=no; fi
  for capyd in "$HOME/.local/bin/capyd" "$(command -v capyd 2>/dev/null || :)"; do
    if [ -n "$capyd" ] && [ -x "$capyd" ]; then printf 'capyd=%s\n' "$(timeout 5 "$capyd" --protocol-version 2>/dev/null </dev/null || :)"; break; fi
  done
  ! grep -qsi '^ *KillUserProcesses *= *yes' /etc/systemd/logind.conf /etc/systemd/logind.conf.d/*.conf || echo kills_on_logout=yes
  case ${XDG_RUNTIME_DIR:-} in /run/user/*) [ "$(loginctl show-user "$(id -un)" -p Linger --value 2>/dev/null || :)" != no ] || echo no_linger=yes ;; esac
  ! command -v flock >/dev/null 2>&1 || echo flock=yes
  find_program "$agent"
  printf 'agent=%s\n' "$BIN"
  [ -n "$BIN" ] || return 0
  printf 'agent_version=%s\n' "$(timeout 30 "$BIN" --version </dev/null 2>/dev/null | grep -Eo '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1)"
  [ "${3:-}" = login ] || return 0
  if signed_in "$agent"; then echo signed_in=yes; else echo signed_in=no; fi
}

# Processes of the agent working in $2 or below.
cmd_running() {
  root=$(cd "$2" && pwd -P)
  for proc in /proc/[0-9]*; do
    cwd=$(readlink "$proc/cwd" 2>/dev/null) || continue
    case $cwd/ in "$root"/*) ;; *) continue ;; esac
    name=$(cat "$proc/comm" 2>/dev/null || :)
    script=$(tr '\0' '\n' < "$proc/cmdline" 2>/dev/null | sed -n 2p || :)
    if [ "$name" = "$1" ] || [ "${script##*/}" = "$1" ] || { [ "$1" = agy ] && [ "$name" = antigravity ]; }; then printf 'pid=%s\n' "${proc#/proc/}"; fi
  done
}

data_dir() {
  case $1 in
    claude) printf %s "${CLAUDE_CONFIG_DIR:-$HOME/.claude}" ;;
    codex) printf %s "${CODEX_HOME:-$HOME/.codex}" ;;
    agy) printf %s "$HOME/.gemini/antigravity-cli" ;;
    opencode) printf %s "$HOME" ;;
  esac
}

# Sets MAIN, the conversation file relative to DATA (empty when there is none).
locate() {
  DATA=$(data_dir "$1"); MAIN=
  case $1 in
    claude) found=$(cd "$DATA/projects" 2>/dev/null && find . -mindepth 2 -maxdepth 2 -type f -name "$2.jsonl" | sed 's/^\./projects/') || found= ;;
    codex) found=$(cd "$DATA/sessions" 2>/dev/null && find . -type f -name "rollout-*-$2.jsonl" | sed 's/^\./sessions/') || found= ;;
    agy) if [ -f "$DATA/conversations/$2.db" ]; then found=conversations/$2.db; else found=; fi ;;
  esac
  [ "$(printf '%s\n' "$found" | wc -l)" -le 1 ] || die "there are several copies of the conversation $2 in $DATA; remove the old ones"
  MAIN=$found
}

# The files that go with the conversation: "<folder in the pack> <path relative to DATA>".
companions() {
  case $1 in
    claude) printf 'side\t%s\n' "${3%.jsonl}" ;;
    agy) printf 'side\tbrain/%s\nnotes\tannotations/%s.pbtxt\n' "$2" "$2" ;;
  esac
}

export_opencode() {
  find_program opencode
  [ -n "$BIN" ] || die "opencode is not installed"
  opencode_run 100 session export "$1" > "$2" && [ -s "$2" ]
}

check_idle() {
  [ "$1" = agy ] || return 0
  find_program agy
  [ -n "$BIN" ] || die "agy is not installed"
  ! timeout 60 "$BIN" conversations list </dev/null 2>/dev/null | grep -F "$2" | grep -qw active || die "Antigravity still has the conversation $2 open; close it (agy server stop) and try again"
}

cmd_locate() {
  if [ "$1" = opencode ]; then
    WORKDIR=$3
    tmp=$(mktemp); trap 'rm -f "$tmp"' EXIT
    if export_opencode "$2" "$tmp"; then printf 'main=%s\nsize=%s\n' "$2" "$(wc -c < "$tmp" | tr -d ' ')"; fi
    return
  fi
  locate "$1" "$2"
  [ -z "$MAIN" ] || printf 'main=%s\nsize=%s\n' "$MAIN" "$(du -sk "$DATA/$MAIN" "$DATA/${MAIN%.jsonl}" 2>/dev/null | awk '{ s += $1 } END { print s * 1024 }')"
}

cmd_pack() {
  agent=$1; id=$2; out=$3; WORKDIR=$4
  umask 077
  rm -rf "$out"; mkdir -p "$out"
  if [ "$agent" = opencode ]; then
    export_opencode "$id" "$out/main" || die "could not export the opencode session $id"
    printf 'main=%s\nsum=%s\n' "$id" "$(sum "$out/main")"
    return
  fi
  check_idle "$agent" "$id"
  locate "$agent" "$id"
  [ -n "$MAIN" ] || die "the conversation $id was not found in $DATA"
  before=$(sum_all "$agent" "$DATA/$MAIN" "$DATA/$MAIN-wal")
  cp "$DATA/$MAIN" "$out/main"
  if [ "$agent" = agy ] && [ -s "$DATA/$MAIN-wal" ]; then cp "$DATA/$MAIN-wal" "$out/wal"; fi
  companions "$agent" "$id" "$MAIN" | while IFS='	' read -r name path; do
    [ ! -e "$DATA/$path" ] || cp -RP "$DATA/$path" "$out/$name"
  done
  find "$out" ! -type f ! -type d -exec rm -f {} +
  [ "$before" = "$(sum_all "$agent" "$DATA/$MAIN" "$DATA/$MAIN-wal")" ] && [ "$before" = "$(sum_all "$agent" "$out/main" "$out/wal")" ] || die "the conversation is still being written; close the agent first"
  printf 'main=%s\nsum=%s\n' "$MAIN" "$before"
}

keep() {
  if [ -e "$1" ] || [ -L "$1" ]; then mkdir -p "$(dirname "$2")"; mv "$1" "$2"; fi
}

install_opencode() {
  id=$1; in=$2; known=$3; backup=$4; dir=$5
  # Present only if an earlier import was killed half way: the session here is then ours.
  importing=$(dirname "$backup")/importing
  if export_opencode "$id" "$backup/main"; then
    [ "$(sum "$backup/main")" != "$(sum "$in/main")" ] || return 0
    [ -e "$importing" ] || case " $known " in *" $(sum "$backup/main") "*) ;; *) die "the conversation $id also changed on this side; it was not replaced" ;; esac
    : > "$importing"
    # Importing over an existing session does nothing and still succeeds, so it is replaced.
    opencode_run 60 session delete "$id" >/dev/null || die "could not replace the opencode session $id"
  fi
  : > "$importing"
  if ! opencode_run 100 session import --directory "$dir" "$in/main" >/dev/null || ! export_opencode "$id" "$backup/check"; then
    [ ! -s "$backup/main" ] || opencode_run 100 session import --directory "$dir" "$backup/main" >/dev/null || :
    die "opencode could not import the conversation; the previous one is in $backup/main"
  fi
  INSTALLED=$(sum "$backup/check")
}

# Installs the pack $3 at $4 (relative to the agent's folder). A copy already there is replaced
# only when its hash is in the list $5, meaning nobody continued it here; it is kept in $6.
cmd_install() {
  agent=$1; id=$2; in=$3; main=$4; known=$5; backup=$6; dir=$7; WORKDIR=$7
  umask 077
  mkdir -p "$backup"
  # What earlier attempts installed here, in case their answer never reached the other machine.
  done_file=$(dirname "$backup")/installed
  known="$known $(cat "$done_file" 2>/dev/null | tr '\n' ' ')"
  if [ "$agent" = opencode ]; then
    INSTALLED=$(sum "$in/main")
    install_opencode "$id" "$in" "$known" "$backup" "$dir"
    printf '%s\n' "$INSTALLED" >> "$done_file"
    rm -f "$(dirname "$backup")/importing"
    printf 'sum=%s\nmain=%s\n' "$INSTALLED" "$id"
    return
  fi
  check_idle "$agent" "$id"
  locate "$agent" "$id"
  main=${MAIN:-$main}
  new=$(sum_all "$agent" "$in/main" "$in/wal")
  if [ -n "$MAIN" ]; then
    old=$(sum_all "$agent" "$DATA/$MAIN" "$DATA/$MAIN-wal")
    case " $new $known " in *" $old "*) ;; *) die "the conversation $id also changed on this side; it was not replaced" ;; esac
  fi
  keep "$DATA/$main" "$backup/main"
  keep "$DATA/$main-wal" "$backup/wal"
  rm -f "$DATA/$main-shm"
  companions "$agent" "$id" "$main" | while IFS='	' read -r name path; do
    [ -e "$in/$name" ] || continue
    keep "$DATA/$path" "$backup/$name"
    mkdir -p "$(dirname "$DATA/$path")"
    cp -R "$in/$name" "$DATA/$path"
  done
  mkdir -p "$(dirname "$DATA/$main")"
  [ ! -f "$in/wal" ] || cp "$in/wal" "$DATA/$main-wal"
  printf '%s\n' "$new" >> "$done_file"
  cp "$in/main" "$DATA/$main.part"
  mv "$DATA/$main.part" "$DATA/$main"
  printf 'sum=%s\nmain=%s\n' "$new" "$main"
}

# Asks the agent itself whether it finds the conversation $2 in $3, without a model request and
# without changing it. `unknown` when this version of the agent does not give a clear answer.
cmd_resumable() {
  agent=$1; id=$2; WORKDIR=$3; answer=
  find_program "$agent"
  [ -n "$BIN" ] || die "$agent is not installed"
  cd "$WORKDIR"
  state=unknown
  case $agent in
    claude)
      # Closed port, no hooks, no project settings, no MCP, no tools: it loads the conversation and fails to send.
      # With an empty environment: a proxy, another provider or a token in it would send it for real.
      off='"ANTHROPIC_BASE_URL":"http://127.0.0.1:9","NO_PROXY":"127.0.0.1","no_proxy":"127.0.0.1"'
      answer=$(env -i HOME="$HOME" PATH="$PATH" ${CLAUDE_CONFIG_DIR:+"CLAUDE_CONFIG_DIR=$CLAUDE_CONFIG_DIR"} NO_PROXY=127.0.0.1 no_proxy=127.0.0.1 \
        ANTHROPIC_BASE_URL=http://127.0.0.1:9 ANTHROPIC_API_KEY=none CLAUDE_CODE_MAX_RETRIES=0 DISABLE_AUTOUPDATER=1 CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 \
        timeout 40 "$BIN" -p --no-session-persistence --setting-sources '' --strict-mcp-config --tools '' \
        --settings "{\"disableAllHooks\":true,\"env\":{$off}}" --resume "$id" x </dev/null 2>&1 | head -c 400 | tr '\n' ' ' || :)
      case $answer in *'No conversation found'*) state=no ;; *ECONNREFUSED* | *'Connection refused'* | *'Connection error'*) state=yes ;; esac ;;
    codex)
      scratch=$(mktemp -d); trap 'rm -rf "$scratch"' EXIT; reply=$scratch/reply; : > "$reply"
      # It leaves when its input ends, so that stays open until it answers.
      { printf '%s\n' '{"id":1,"method":"initialize","params":{"clientInfo":{"name":"capy-move-to-machine","version":"1"}}}' '{"method":"initialized"}' \
        "{\"id\":2,\"method\":\"thread/read\",\"params\":{\"threadId\":\"$id\",\"includeTurns\":false}}"
        tries=0
        while [ "$tries" -lt 50 ] && [ ! -e "$reply.done" ] && ! grep -q '"id":2[,}]' "$reply"; do sleep 0.2; tries=$((tries + 1)); done
      } | { timeout 15 "$BIN" app-server 2>/dev/null > "$reply" || :; : > "$reply.done"; }
      answer=$(grep '"id":2[,}]' "$reply" | head -c 400 || :)
      case $answer in *'"error"'*'not loaded'* | *'"error"'*'not found'* | *'"error"'*'no rollout'*) state=no ;; *'"error"'*) ;; *'"result"'*) state=yes; answer= ;; esac ;;
    opencode)
      scratch=$(mktemp -d); trap 'rm -rf "$scratch"' EXIT; ERRORS=$scratch/errors
      if opencode_run 100 session export "$id" > "$scratch/out" && [ -s "$scratch/out" ]; then
        state=yes
      else
        answer=$(head -c 400 "$ERRORS" 2>/dev/null | tr '\n' ' ' || :)
        case $answer in *[Ss]'ession not found'*) state=no ;; esac
      fi ;;
    agy)
      if timeout 60 "$BIN" conversations list </dev/null 2>/dev/null | grep -qF "$id"; then state=yes; fi ;;
  esac
  printf 'resumable=%s\ndetail=%s\n' "$state" "$answer"
}

main() {
  set -eu
  LC_ALL=C; export LC_ALL
  # Not in the project: an agent may load configuration from the folder it starts in.
  cd "${HOME:-/}"
  command=$1; shift
  case $command in
    probe | running | locate | pack | install | resumable) "cmd_$command" "$@" ;;
    *) die "unknown command $command" ;;
  esac
}
main "$@"; exit
