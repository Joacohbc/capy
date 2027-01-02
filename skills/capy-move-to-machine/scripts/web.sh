# Installs and runs capy-web on the destination, as `sh -s -- <command> <args>`. It lives in a folder
# of its own, with its own capyd and interface: a capy already installed there is never touched.

die() { printf 'capy-move-to-machine: %s\n' "$*" >&2; exit 1; }
protocol() { timeout 5 "$1" --protocol-version 2>/dev/null </dev/null || :; }

# The process $1, only if it is a capy-web that this skill installed.
ours() {
  case $1 in '' | *[!0-9]*) return 1 ;; esac
  tr '\0' '\n' < "/proc/$1/cmdline" 2>/dev/null | head -n 2 | grep -q "^$BASE/[0-9a-f]*/capy-web$"
}

in_use() {
  for line in /proc/[0-9]*/cmdline; do
    if tr '\0' '\n' < "$line" 2>/dev/null | head -n 2 | grep -qF "$1/"; then return 0; fi
  done
  return 1
}

# Where capy keeps its socket. The fallback is in /tmp, where anybody can create it first: then it
# is only used if it belongs to this user.
find_runtime() {
  if [ -n "${XDG_RUNTIME_DIR:-}" ]; then RUNTIME=$XDG_RUNTIME_DIR/capy; else RUNTIME=/tmp/capy-$(id -u); fi
}

own_runtime() {
  [ -e "$RUNTIME" ] || [ -L "$RUNTIME" ] || mkdir -m 700 "$RUNTIME" 2>/dev/null || :
  [ ! -L "$RUNTIME" ] && [ -d "$RUNTIME" ] && [ "$(stat -c %u "$RUNTIME")" = "$(id -u)" ] || die "$RUNTIME belongs to another user of the destination: capy-web was not started"
  chmod 700 "$RUNTIME"
}

# A capyd already running there owns the user's terminals: capy-web can only join one that speaks
# the same protocol, and it is never replaced. Its program may have been updated since it started.
check_daemon() {
  [ -d "$RUNTIME" ] && [ ! -L "$RUNTIME" ] && [ "$(stat -c %u "$RUNTIME")" = "$(id -u)" ] || return 0
  pid=$(head -c 20 "$RUNTIME/capyd.pid" 2>/dev/null || :)
  case $pid in '' | *[!0-9]*) return 0 ;; esac
  [ "$(stat -c %u "/proc/$pid" 2>/dev/null)" = "$(id -u)" ] || return 0
  case $(readlink "/proc/$pid/exe" 2>/dev/null) in */capyd | */capyd' (deleted)') ;; *) return 0 ;; esac
  [ "$(protocol "/proc/$pid/exe")" = "$(protocol "$1/capyd")" ] || die "a capyd of another version is running on the destination with terminals open; update capy there, or close them, and try again"
}

cmd_has() {
  if [ -e "$BASE/$1/.ok" ]; then echo has=yes; else echo has=no; fi
}

# Unpacks $2 as the version $1, tries it, and removes earlier versions that nothing uses.
cmd_install() {
  dir=$BASE/$1
  umask 077
  mkdir -p "$BASE"
  rm -rf "$dir.part"; mkdir "$dir.part"
  tar -C "$dir.part" -xzf "$2"
  rm -f "$2"
  for file in capy-web capyd dist/index.html; do [ -f "$dir.part/$file" ] || die "the package has no $file"; done
  chmod 700 "$dir.part/capy-web" "$dir.part/capyd"
  version=$(timeout 10 "$dir.part/capy-web" --version 2>/dev/null </dev/null) && [ -n "$(protocol "$dir.part/capyd")" ] \
    || die "this capy-web does not run on the destination (another C library?): use --web-from with the static release capy-web-<version>-linux-$(uname -m).tar.gz, unpacked"
  : > "$dir.part/.ok"
  if in_use "$dir"; then rm -rf "$dir.part"; else rm -rf "$dir"; mv "$dir.part" "$dir"; fi
  for old in "$BASE"/*; do
    if [ "$old" != "$dir" ] && [ -e "$old/.ok" ] && ! in_use "$old"; then rm -rf "$old"; fi
  done
  check_daemon "$dir"
  printf 'version=%s\n' "$version"
}

# Leaves the Space $1 (the file $2) where capy looks for them (D41, D45). With $3 = `join`, where the one
# already running does: it can have been started with another state folder. `stop` needs to know it later.
cmd_space() {
  state=${XDG_STATE_HOME:-$HOME/.local/state}
  if [ "$3" = join ]; then
    must_run
    state=${STATE:-$HOME/.local/state}
  fi
  spaces=$state/capy/spaces
  umask 077
  mkdir -p "$spaces"
  printf '%s\n' "$spaces" > "$(dirname "$2")/spaces"
  (
    flock -w 5 9 || die "the Spaces of the destination are busy; try again"
    if [ -e "$spaces/$1.json" ]; then rm -f "$2"; else mv "$2" "$spaces/$1.json"; fi
  ) 9>> "$spaces/.lock"
}

show() {
  url=$(sed -n 's/^ *http:\/\/127\.0\.0\.1:\([0-9]*\)\/#token=\([A-Za-z0-9_-]*\)$/\1 \2/p' "$1/web.log" 2>/dev/null | head -n 1)
  [ -n "$url" ] || return 1
  printf 'port=%s\ntoken=%s\n' "${url% *}" "${url#* }"
}

# A function of awk, which cannot read hexadecimal by itself.
HEX='function hex(s,  i, n) { for (i = 1; i <= length(s); i++) n = n * 16 + index("123456789ABCDEF", substr(s, i, 1)); return n + 0 }'

words() { tr '\0' '\n' < "$1" 2>/dev/null; }

# Whether the process $1 is a capy-web that the user keeps running here, whoever installed it.
theirs() {
  [ "$(stat -c %u "/proc/$1" 2>/dev/null)" = "$(id -u)" ] || return 1
  # Processes of another namespace can be visible here, even with the same user: not ours to use.
  # In another network, its address leads here to a different server, which would get the key.
  for kind in pid net; do
    space=$(readlink "/proc/$1/ns/$kind" 2>/dev/null) && [ "$space" = "$(readlink "/proc/self/ns/$kind")" ] || return 1
  done
  # Read once: a process that is ending, or turning into another one, must not pass for lack of data.
  exe=$(readlink "/proc/$1/exe" 2>/dev/null) && line=$(words "/proc/$1/cmdline") && [ -n "$line" ] || return 1
  # The name alone could be anything, such as an editor with that file open. A script runs in a shell.
  case $exe in
    */capy-web | */capy-web' (deleted)') ;;
    */sh | */dash | */bash | */busybox) printf '%s\n' "$line" | sed -n 2p | grep -q '/capy-web$' || return 1 ;;
    *) return 1 ;;
  esac
  # Another home means other Spaces: what is added here would not show there.
  [ "$(words "/proc/$1/environ" | sed -n 's/^HOME=//p' | head -n 1)" = "$HOME" ] || return 1
  # The one of the desktop app accepts a single address and closes with the app.
  ! printf '%s\n' "$line" | grep -qx -e --origin || return 1
  ! printf '%s\n' "$line" | head -n 2 | grep -q "^$BASE/[0-9a-f]*/capy-web$" || return 1
  [ "$(readlink "/proc/$1/exe" 2>/dev/null)" = "$exe" ]
}

# The value of the option $2 of the process $1.
option() { words "/proc/$1/cmdline" | sed -n "/^$2\$/{n;p;q;}"; }

# The numeric address and the port where the process $1 listens. Its options do not say it: a script
# can start the real one with others, and a name can lead to the server of another user.
socket_of() {
  sockets=$(ls -l "/proc/$1/fd" 2>/dev/null | sed -n 's/.*socket:\[\([0-9]*\)\]$/\1/p' | tr '\n' ' ')
  cat "/proc/$1/net/tcp" "/proc/$1/net/tcp6" 2>/dev/null | awk -v sockets=" $sockets" "$HEX"'
    # The kernel writes each group of 4 bytes backwards.
    function ip4(s) { return hex(substr(s, 7, 2)) "." hex(substr(s, 5, 2)) "." hex(substr(s, 3, 2)) "." hex(substr(s, 1, 2)) }
    function ip6(s,  i, w, out) {
      if (s ~ /^0+$/) return "::"
      if (s ~ /^0+FFFF0000[0-9A-F]+$/ && substr(s, 17, 8) == "FFFF0000") return ip4(substr(s, 25))
      for (i = 1; i <= 25; i += 8) { w = substr(s, i, 8); out = out (i > 1 ? ":" : "") substr(w, 7, 2) substr(w, 5, 2) ":" substr(w, 3, 2) substr(w, 1, 2) }
      return tolower(out)
    }
    $4 == "0A" && index(sockets, " " $10 " ") { split($2, at, ":"); print (length(at[1]) == 8 ? ip4(at[1]) : ip6(at[1])), hex(at[2]); exit }'
}

# Looks for the capy-web already running here, better one whose key is known, and sets SOCKET to where it
# listens, STATE to its state folder and KEY to its key, when it was given one: a random one is only
# printed when it starts. All is read at once, because this can be a copy of it that is about to end.
find_running() {
  SOCKET=
  for proc in /proc/[0-9]*; do
    theirs "${proc#/proc/}" || continue
    socket=$(socket_of "${proc#/proc/}"); given=$(words "$proc/environ")
    [ -n "$socket" ] && [ -n "$given" ] || continue
    # The option wins, as in capy-web.
    key=$(option "${proc#/proc/}" --token)
    [ -n "$key" ] || key=$(printf '%s\n' "$given" | sed -n 's/^CAPY_WEB_TOKEN=//p' | head -n 1)
    KEY=$(printf '%s\n' "$key" | grep -x '[A-Za-z0-9_-]\{16,\}' || :)
    SOCKET=$socket; STATE=$(printf '%s\n' "$given" | sed -n 's/^XDG_STATE_HOME=//p' | head -n 1)
    [ -z "$KEY" ] || return 0
  done
  [ -n "$SOCKET" ]
}

must_run() { find_running || die "the capy-web that was running on the destination is not running now: start it there, and try again"; }

# Only whether there is one, and whether its key can be known. The key itself does not leave this machine.
cmd_running() {
  if ! find_running; then echo running=no; return 0; fi
  echo running=yes
  if [ -n "$KEY" ]; then echo key=known; else echo key=unknown; fi
}

# Who listens on the ports $1 to $2 of this machine: somebody else could pass for capy-web and get
# its key. From `open` up any user can take a port. The system goes first, also for a user who is root:
# a proxy is not another program of theirs.
cmd_listener() {
  echo "open=$(cat /proc/sys/net/ipv4/ip_unprivileged_port_start 2>/dev/null || echo 1024)"
  cat /proc/net/tcp /proc/net/tcp6 2>/dev/null | awk -v from="$1" -v to="$2" -v me="$(id -u)" "$HEX"'
    $4 == "0A" && (port = hex(substr($2, length($2) - 3))) >= from + 0 && port <= to + 0 { if ($8 == 0) root = 1; else if ($8 == me) mine = 1; else other = 1 }
    END { print "owner=" (other ? "other" : mine ? "mine" : root ? "root" : "none") }'
}

# The key goes only to a user who is looking: $1 is `show` or `hide`.
cmd_join() {
  must_run
  printf 'bind=%s\nport=%s\n' "${SOCKET% *}" "${SOCKET#* }"
  [ "$1" != show ] || printf 'token=%s\n' "$KEY"
}

# Ends the capy-web of $1, if it is ours. It keeps its pid file while it is alive.
end_web() {
  pid=$(cat "$1/web.pid" 2>/dev/null || :)
  ours "$pid" || return 0
  kill "$pid" 2>/dev/null || :
  for i in $(seq 1 20); do
    if ! ours "$pid"; then ENDED=yes; return 0; fi
    [ "$i" != 15 ] || kill -9 "$pid" 2>/dev/null || :
    sleep 0.2
  done
  die "capy-web (pid $pid) does not stop on the destination"
}

# Runs capy-web with the environment this script was given: every terminal there inherits it.
launch() {
  umask "$USER_UMASK"
  if [ -n "$USER_LC_ALL" ]; then LC_ALL=$USER_LC_ALL; else unset LC_ALL; fi
  # Nothing in the environment may replace the approved interface or the random key.
  unset CAPY_WEB_TOKEN CAPY_WEB_DIST
  exec setsid "$1/capy-web" --bind 127.0.0.1 --port "$2" --dist "$1/dist" --socket "$RUNTIME/capyd.sock"
}

# Starts the version $1, detached from this connection, keeping its files in $2. $3 is as in `join`.
cmd_start() {
  started=$(start_web "$1" "$2")
  if [ "$3" = show ]; then printf '%s\n' "$started"; else printf '%s\n' "$started" | grep -v '^token='; fi
}

start_web() {
  dir=$BASE/$1; run=$2
  umask 077
  if ours "$(cat "$run/web.pid" 2>/dev/null || :)" && show "$run"; then return 0; fi
  end_web "$run"
  [ -e "$dir/.ok" ] || die "capy-web is not installed on the destination"
  own_runtime
  check_daemon "$dir"
  mkdir -p "$run"
  port=7474
  while [ "$port" -lt 7494 ]; do
    : > "$run/web.log"
    ( launch "$dir" "$port" ) </dev/null >"$run/web.log" 2>&1 &
    pid=$!
    printf '%s\n' "$pid" > "$run/web.pid"
    for _ in $(seq 1 30); do
      kill -0 "$pid" 2>/dev/null || break
      ! show "$run" >/dev/null || break
      sleep 0.2
    done
    if kill -0 "$pid" 2>/dev/null && show "$run"; then return 0; fi
    end_web "$run"
    rm -f "$run/web.pid"
    grep -q 'os error 98' "$run/web.log" || break
    port=$((port + 1))
  done
  die "capy-web did not start: $(head -c 400 "$run/web.log")"
}

# Stops the capy-web of $1. The Space $2 goes too if nobody opened it: it would resume an old conversation.
cmd_stop() {
  ENDED=no
  end_web "$1"
  [ "$ENDED" = no ] || echo stopped=yes
  rm -f "$1/web.pid" "$1/web.log"
  [ -n "${2:-}" ] || return 0
  file=$(cat "$(dirname "$1")/spaces" 2>/dev/null || printf '%s\n' "${XDG_STATE_HOME:-$HOME/.local/state}/capy/spaces")/$2.json
  if grep -q '"rev":1,"savedUnix":0,' "$file" 2>/dev/null; then rm -f "$file"; fi
}

main() {
  set -eu
  USER_UMASK=$(umask); USER_LC_ALL=${LC_ALL:-}
  LC_ALL=C; export LC_ALL
  cd "${HOME:-/}"
  # Resolved, as the kernel shows it for the processes that run from here.
  BASE=$(pwd -P)/.local/share/capy-delegate
  find_runtime
  command=$1; shift
  case $command in
    has | install | join | listener | running | space | start | stop) "cmd_$command" "$@" ;;
    *) die "unknown command $command" ;;
  esac
}
main "$@"; exit
