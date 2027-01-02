# Moves the whole state of a git working copy: branches, tags, stashes, index and files.
# The same script runs on both machines, as `sh -s -- <command> <args>`; everything is inside
# functions so a child process reading stdin can never swallow the rest of the script.
#
# The working tree and the index travel as two throwaway commits, so git itself hashes and checks
# every byte. A snapshot writes nothing in the source repository.

die() { printf 'capy-move-to-machine: %s\n' "$*" >&2; exit 1; }

g() { git -C "$ROOT" -c core.hooksPath=/dev/null -c core.fsmonitor=false -c gc.auto=0 -c maintenance.auto=false -c advice.addEmbeddedRepo=false -c log.showSignature=false "$@"; }

open_repo() {
  ROOT=$(cd "$1" 2>/dev/null && pwd -P) || die "no such folder: $1"
  case $ROOT in *'"'* | *'\'*) die "unsupported character in the path $ROOT" ;; esac
  TOP=$(git -C "$ROOT" rev-parse --show-toplevel 2>/dev/null) || die "$ROOT is not a git repository"
  [ "$TOP" = "$ROOT" ] || die "$ROOT is inside the repository $TOP; use its root"
  GITDIR=$(g rev-parse --absolute-git-dir)
  COMMON=$(cd "$ROOT" && cd "$(git rev-parse --git-common-dir)" && pwd -P)
}

check_state() {
  for f in MERGE_HEAD CHERRY_PICK_HEAD REVERT_HEAD BISECT_LOG rebase-merge rebase-apply; do
    [ ! -e "$GITDIR/$f" ] || die "a merge, rebase or similar is in progress in $ROOT ($f); finish or abort it first"
  done
  [ -z "$(g ls-files -u | head -n 1)" ] || die "there are unresolved conflicts in $ROOT"
  [ ! -e "$GITDIR/index.lock" ] || die "another git process is using $ROOT (index.lock)"
  [ "$(g config --bool core.sparseCheckout || echo false)" != true ] || die "sparse checkouts are not supported"
}

check_source() {
  check_state
  g rev-parse -q --verify HEAD >/dev/null || die "the repository has no commits yet; make one first"
  [ "$(g rev-parse --is-shallow-repository)" = false ] || die "the clone is shallow; run: git fetch --unshallow"
  [ -z "$(g config extensions.partialClone || true)" ] || die "partial clones are not supported"
}

hidden_files() { g ls-files -v -z | tr '\0' '\n' | sed -n "s/^$1 //p"; }

# Sets INDEX_TREE and WORK_TREE and leaves an up-to-date index of every file in $1/index.
# With $2 the new objects go to that object folder instead of the repository.
trees() {
  rm -f "$1/index"
  [ ! -f "$GITDIR/index" ] || cp "$GITDIR/index" "$1/index"
  g ls-files -o --exclude-standard -z | tr '\0' '\n' | grep '/$' > "$1/nested" || :
  if [ -n "${2:-}" ]; then
    GIT_OBJECT_DIRECTORY=$2 GIT_ALTERNATE_OBJECT_DIRECTORIES="\"$COMMON/objects\""
    export GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES
  fi
  GIT_INDEX_FILE=$1/index
  export GIT_INDEX_FILE
  # Edits hidden with skip-worktree or assume-unchanged count too; a missing file is not a deletion.
  hidden_files '[a-zS]' | while IFS= read -r file; do
    if [ -e "$ROOT/$file" ] || [ -L "$ROOT/$file" ]; then printf '%s\0' "$file"; fi
  done > "$1/hidden"
  if [ -s "$1/hidden" ]; then
    g update-index -z --no-skip-worktree --stdin < "$1/hidden"
    g update-index -z --no-assume-unchanged --stdin < "$1/hidden"
  fi
  INDEX_TREE=$(g write-tree) || die "could not read the index of $ROOT"
  set -- "$1" .
  scratch=$1; shift
  while IFS= read -r nested; do set -- "$@" ":(exclude,literal)${nested%/}"; done < "$scratch/nested"
  g add -A -- "$@" || die "could not read the files of $ROOT"
  WORK_TREE=$(g write-tree) || die "could not read the files of $ROOT"
  unset GIT_INDEX_FILE
}

plain_objects() { unset GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES; }

read_head() {
  HEAD_REF=$(g symbolic-ref -q HEAD || echo detached)
  HEAD_OID=$(g rev-parse -q --verify HEAD || echo none)
}

print_state() {
  printf 'head_ref=%s\nhead_oid=%s\nindex_tree=%s\nwork_tree=%s\n' "$HEAD_REF" "$HEAD_OID" "$INDEX_TREE" "$WORK_TREE"
}

commit_tree() {
  tree=$1; message=$2; shift 2
  GIT_AUTHOR_NAME=capy-move-to-machine GIT_AUTHOR_EMAIL=capy-move-to-machine@localhost GIT_COMMITTER_NAME=capy-move-to-machine GIT_COMMITTER_EMAIL=capy-move-to-machine@localhost \
    g commit-tree "$tree" -m "$message" "$@"
}

list_refs() { g for-each-ref --format='%(objectname) %(refname) %(symref)' refs/heads refs/tags refs/remotes | awk 'NF == 2 { print $1, $2 }'; }

cmd_state() {
  open_repo "$1"
  check_state
  tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
  mkdir "$tmp/objects"
  read_head
  trees "$tmp" "$tmp/objects"
  print_state
}

cmd_refs() { open_repo "$1"; list_refs; }

# Commits this side already has, so the other one sends only what is missing.
cmd_tips() { open_repo "$1"; g for-each-ref --format='%(objectname)' | sort -u | head -n 4000; }

cmd_snapshot() {
  open_repo "$1"; out=$2; tips=${3:-}
  check_source
  umask 077
  rm -rf "$out"; mkdir -p "$out/tmp"
  bare=$out/tmp/x.git
  format=$(g rev-parse --show-object-format)
  git init -q --bare --template= --object-format="$format" "$bare"
  printf '%s\n' "$COMMON/objects" > "$bare/objects/info/alternates" 2>/dev/null || { mkdir -p "$bare/objects/info"; printf '%s\n' "$COMMON/objects" > "$bare/objects/info/alternates"; }
  read_head
  trees "$out/tmp" "$bare/objects"
  # A fixed date gives the same commits again when an interrupted command is repeated.
  GIT_AUTHOR_DATE="@$(g show -s --format=%ct "$HEAD_OID") +0000"; GIT_COMMITTER_DATE=$GIT_AUTHOR_DATE
  export GIT_AUTHOR_DATE GIT_COMMITTER_DATE
  index_commit=$(commit_tree "$INDEX_TREE" 'capy-move-to-machine: index' -p "$HEAD_OID")
  work_commit=$(commit_tree "$WORK_TREE" 'Work in progress (capy-move-to-machine)' -p "$HEAD_OID")
  unset GIT_AUTHOR_DATE GIT_COMMITTER_DATE
  # Always new, because git refuses to write a bundle with nothing in it.
  unique=$(commit_tree "$INDEX_TREE" "capy-move-to-machine: $(date +%s%N)" -p "$HEAD_OID")
  plain_objects
  list_refs > "$out/refs"
  g stash list --format='%H %gs' > "$out/stashes"
  {
    awk '{ print "create refs/capy-delegate/out/" $2 " " $1 }' "$out/refs"
    awk '{ print "create refs/capy-delegate/out/stash/" NR " " $1 }' "$out/stashes"
    printf 'create refs/capy-delegate/out/index %s\ncreate refs/capy-delegate/out/work %s\ncreate refs/capy-delegate/out/head %s\ncreate refs/capy-delegate/out/unique %s\n' "$index_commit" "$work_commit" "$HEAD_OID" "$unique"
  } | git --git-dir="$bare" update-ref --stdin
  git --git-dir="$bare" for-each-ref --format='%(refname)' > "$out/tmp/revs"
  if [ -n "$tips" ] && [ -s "$tips" ]; then
    git --git-dir="$bare" cat-file --batch-check='%(objecttype) %(objectname)' < "$tips" | awk '$1 == "commit" || $1 == "tag" { print "^" $2 }' >> "$out/tmp/revs"
  fi
  git --git-dir="$bare" bundle create "$out/bundle" --stdin < "$out/tmp/revs" 2> "$out/tmp/err" || { cat "$out/tmp/err" >&2; die "could not pack the repository"; }
  { print_state; printf 'format=%s\nindex_commit=%s\nwork_commit=%s\n' "$format" "$index_commit" "$work_commit"; } > "$out/manifest"
  sed 's/^/nested=/' "$out/tmp/nested" >> "$out/manifest"
  rm -rf "$out/tmp"
  cat "$out/manifest"
}

value() { sed -n "s/^$1=//p" "$2" | head -n 1; }

# A snapshot comes from another machine, which may be compromised: its values reach git as
# arguments and ref names, so nothing but object ids and plain refs is accepted.
check_incoming() {
  awk '
    function oid(v) { return v ~ /^[0-9a-f]+$/ && (length(v) == 40 || length(v) == 64) }
    FILENAME == ARGV[1] {
      key = substr($0, 1, index($0, "=") - 1); v = substr($0, index($0, "=") + 1)
      if (key ~ /^(head_oid|index_tree|work_tree|index_commit|work_commit)$/) { if (!oid(v) || seen[key]++) bad = 1; found++ }
      else if (key == "head_ref") { if (seen[key]++ || (v != "detached" && v !~ /^refs\/heads\/[^ ]+$/)) bad = 1; found++ }
      else if (key != "format" && key != "nested") bad = 1
      next
    }
    function name(r) { return r ~ /^refs\/(heads|tags|remotes)\/./ && r !~ /[\001-\040\177~^:?*\\[]/ && r !~ /\.\.|@\{|\/\/|\/\.|\.lock\/|\.lock$|[.\/]$/ }
    # The whole line, because blanks that awk ignores would be part of the name elsewhere.
    FILENAME == ARGV[2] { if ($0 != $1 " " $2 || !oid($1) || !name($2) || seen[$2]++) bad = 1; next }
    !oid($1) { bad = 1 }
    END { exit (bad || found != 6) }
  ' "$1/manifest" "$1/refs" "$1/stashes" || die "the other side sent invalid data; nothing was changed"
  head_ref=$(value head_ref "$1/manifest")
  [ "$head_ref" = detached ] || git check-ref-format "$head_ref" || die "the other side sent an invalid branch name; nothing was changed"
}

fetch_bundle() {
  check_incoming "$1"
  g fetch -q --no-tags --no-write-fetch-head --recurse-submodules=no "$1/bundle" '+refs/capy-delegate/out/*:refs/capy-delegate/in/*' || die "could not unpack the repository"
  work=$(value work_commit "$1/manifest"); index=$(value index_commit "$1/manifest"); head=$(value head_oid "$1/manifest")
  # One parent each: another one would bring history that nobody was shown.
  if g rev-parse -q --verify "$work^2" >/dev/null || g rev-parse -q --verify "$index^2" >/dev/null; then drop_incoming; die "the other side sent data that does not match; nothing was changed"; fi
  got=$(g rev-parse "$work^{tree}" "$index^{tree}" "$work^1" "$index^1" "$head^{commit}" 2>/dev/null | tr '\n' ' ') || :
  [ "$got" = "$(value work_tree "$1/manifest") $(value index_tree "$1/manifest") $head $head $head " ] || { drop_incoming; die "the other side sent data that does not match; nothing was changed"; }
  while read -r oid _; do
    g rev-parse -q --verify "$oid^2^{commit}" >/dev/null || { drop_incoming; die "the other side sent an invalid stash; nothing was changed"; }
  done < "$1/stashes"
}

drop_incoming() { g for-each-ref --format='delete %(refname)' refs/capy-delegate/in | g update-ref --stdin; }

# Rehearses the ref changes in the file $1, so a name collision shows up before any file changes.
try_refs() {
  { echo start; cat "$1"; echo prepare; echo abort; } | g update-ref --stdin >/dev/null 2> "$1.err" || { drop_incoming; die "nothing was changed in $ROOT: its branches cannot be updated ($(tail -n 1 "$1.err"))"; }
}

add_stashes() {
  g stash list --format='%H' > "$2/have"
  awk '{ line[NR] = $0 } END { for (i = NR; i > 0; i--) print line[i] }' "$1/stashes" > "$2/stashes"
  while read -r oid message; do
    grep -qx "$oid" "$2/have" || GIT_COMMITTER_NAME=capy-move-to-machine GIT_COMMITTER_EMAIL=capy-move-to-machine@localhost g stash store -m "$message" "$oid"
  done < "$2/stashes"
}

# Stops if the snapshot would write over something git does not know here, such as an ignored .env:
# `git read-tree` replaces those without asking. Needs the index left by `trees` in $1.
check_in_the_way() {
  [ -n "$(g ls-tree "$WORK_TREE" | head -n 1)" ] || [ -n "$(ls -A "$ROOT" | grep -vx .git || :)" ] || return 0
  g diff-tree -r --no-renames --diff-filter=A --name-only -z "$WORK_TREE" "$2" | tr '\0' '\n' > "$1/added"
  while IFS= read -r path; do
    first=$path
    while [ -n "$path" ]; do
      if [ "$path" = "$first" ] || [ -L "$ROOT/$path" ] || [ ! -d "$ROOT/$path" ]; then
        if [ -e "$ROOT/$path" ] || [ -L "$ROOT/$path" ]; then
          [ -z "$(GIT_INDEX_FILE=$1/index g ls-files -o -- ":(literal)$path" | head -n 1)" ] || { drop_incoming; die "nothing was changed in $ROOT: a file there is in the way: $path"; }
        fi
      fi
      case $path in */*) path=${path%/*} ;; *) path= ;; esac
    done
  done < "$1/added"
}

# Not on a file deleted on the other side: the mark would hide that it is gone.
hide() { [ ! -e "$ROOT/$2" ] && [ ! -L "$ROOT/$2" ] || g update-index "$1" -- "$2" 2>/dev/null || :; }

# Makes the working copy equal to the snapshot in $2, keeping what it replaces under
# refs/capy-delegate/backup/$3. The files change first, because that is
# the step that can refuse. With $4 = own the copy belongs to this move: a branch renamed on
# the other side (`a` to `a/b`) replaces the old one, which is kept in the backup.
cmd_restore() {
  open_repo "$1"; in=$2; stamp=$3; own=${4:-}
  check_state
  check_incoming "$in"
  tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
  read_head
  list_refs > "$tmp/current"
  awk 'FILENAME == ARGV[1] { have[$2] = $1; next } { old = ($2 in have) ? have[$2] : "none" } old != $1 { print $1, $2, old }' "$tmp/current" "$in/refs" > "$tmp/changes"
  g for-each-ref --format='%(refname)%09%(worktreepath)' refs/heads > "$tmp/worktrees"
  while read -r _ ref _; do
    where=$(awk -F '\t' -v ref="$ref" '$1 == ref { print $2 }' "$tmp/worktrees")
    [ -z "$where" ] || [ "$where" = "$ROOT" ] || die "the branch $ref is checked out in $where"
  done < "$tmp/changes"
  where=$(awk -F '\t' -v ref="$head_ref" '$1 == ref { print $2 }' "$tmp/worktrees")
  [ -z "$where" ] || [ "$where" = "$ROOT" ] || die "the branch $head_ref is checked out in $where"
  fetch_bundle "$in"
  backup=refs/capy-delegate/backup/$stamp
  if [ "$own" = own ]; then
    awk 'FILENAME == ARGV[1] { sent[$2] = 1; next }
      FILENAME == ARGV[2] { if ($3 == "none") added[$2] = 1; next }
      !($2 in sent) { for (a in added) if (index(a, $2 "/") == 1 || index($2, a "/") == 1) { print; break } }' "$in/refs" "$tmp/changes" "$tmp/current" > "$tmp/collide"
    while read -r oid ref; do
      g update-ref "$backup/$ref" "$oid"
      [ "$HEAD_REF" != "$ref" ] || g update-ref --no-deref HEAD "$HEAD_OID"
      g update-ref -d "$ref" "$oid"
    done < "$tmp/collide"
  fi
  awk '{ print "update " $2 " " $1 ($3 == "none" ? "" : " " $3) }' "$tmp/changes" > "$tmp/updates"
  try_refs "$tmp/updates"
  if [ "$head_ref" != detached ]; then
    tip=$(awk -v ref="$head_ref" '$2 == ref { print $1 }' "$tmp/changes")
    [ "${tip:-$(g rev-parse -q --verify "$head_ref" || :)}" = "$(value head_oid "$in/manifest")" ] || { drop_incoming; die "nothing was changed in $ROOT: $head_ref is different on each side"; }
  fi
  trees "$tmp"
  check_in_the_way "$tmp" "$(value work_tree "$in/manifest")"
  if [ "$HEAD_OID" != none ]; then set -- -p "$HEAD_OID"; else set --; fi
  if [ "$HEAD_OID" != none ] || [ -n "$(g ls-tree "$WORK_TREE" | head -n 1)" ]; then
    {
      printf 'create %s/index %s\n' "$backup" "$(commit_tree "$INDEX_TREE" 'capy-move-to-machine: replaced index' "$@")"
      printf 'create %s/work %s\n' "$backup" "$(commit_tree "$WORK_TREE" 'capy-move-to-machine: replaced files' "$@")"
      awk -v b="$backup" '$3 != "none" { print "create " b "/" $2 " " $3 }' "$tmp/changes"
    } | g update-ref --stdin
    printf 'backup=%s\n' "$backup"
  fi
  # New files of this side that the other one deleted or started to ignore.
  g diff-tree -r --no-renames --diff-filter=A --name-only -z "$INDEX_TREE" "$WORK_TREE" | tr '\0' '\n' | sort > "$tmp/untracked"
  g diff-tree -r --no-renames --diff-filter=D --name-only -z "$WORK_TREE" "$(value work_tree "$in/manifest")" | tr '\0' '\n' | sort | comm -12 - "$tmp/untracked" | sed 's/^/removed=/'
  hidden_files '[Ss]' > "$tmp/skip"; hidden_files '[a-z]' > "$tmp/assume"
  GIT_INDEX_FILE=$tmp/index g read-tree -m -u "$WORK_TREE" "$(value work_tree "$in/manifest")" || { drop_incoming; die "git could not update the files of $ROOT"; }
  g update-ref -m 'capy-move-to-machine' --stdin < "$tmp/updates"
  if [ "$head_ref" = detached ]; then
    g update-ref --no-deref -m 'capy-move-to-machine' HEAD "$(value head_oid "$in/manifest")"
  else
    g symbolic-ref -m 'capy-move-to-machine' HEAD "$head_ref"
  fi
  g read-tree "$(value index_tree "$in/manifest")"
  g update-index -q --refresh >/dev/null || :
  while IFS= read -r file; do hide --skip-worktree "$file"; done < "$tmp/skip"
  while IFS= read -r file; do hide --assume-unchanged "$file"; done < "$tmp/assume"
  add_stashes "$in" "$tmp"
  drop_incoming
  read_head
  trees "$tmp"
  print_state
}

# Brings the snapshot in as branches delegate/$3…, without touching the files, the index or HEAD.
# $4 has the other refs to create, as "<oid> <new name>".
cmd_branches() {
  open_repo "$1"; in=$2; id=$3; others=$4
  tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
  fetch_bundle "$in"
  work_tree=$(value work_tree "$in/manifest"); index_tree=$(value index_tree "$in/manifest")
  committed=$(g rev-parse "$head^{tree}")
  {
    if [ "$work_tree" = "$committed" ]; then printf '%s' "$head"; else printf '%s' "$work"; fi
    printf ' refs/heads/delegate/%s\n' "$id"
    # What was staged there, when the files alone do not show it.
    if [ "$index_tree" != "$committed" ] && [ "$index_tree" != "$work_tree" ]; then printf '%s refs/heads/delegate/%s-staged-changes\n' "$index" "$id"; fi
    cat "$others"
  } > "$tmp/new"
  while read -r oid ref; do
    old=$(g rev-parse -q --verify "$ref" || :)
    [ -z "$old" ] || [ "$old" = "$oid" ] || { drop_incoming; die "$ref already exists with other commits; rename it first"; }
    case $ref in refs/heads/delegate/"$id"* | refs/tags/?*) ;; *) drop_incoming; die "unexpected name $ref" ;; esac
  done < "$tmp/new"
  awk '{ print "update " $2 " " $1 }' "$tmp/new" > "$tmp/updates"
  try_refs "$tmp/updates"
  g update-ref -m 'capy-move-to-machine' --stdin < "$tmp/updates"
  add_stashes "$in" "$tmp"
  drop_incoming
  sed -e 's/^[^ ]* refs\/heads\//branch=/' -e 's/^[^ ]* refs\/tags\//tag=/' "$tmp/new"
}

# Validates a downloaded snapshot and prints its state.
cmd_incoming() { check_incoming "$1"; cat "$1/manifest"; }

# Which branches of $3 ("<old oid> <new oid> <ref>") lost commits on the other side. It is checked
# here, with the objects at hand, and not asked to the other machine.
cmd_rewritten() {
  open_repo "$1"
  fetch_bundle "$2"
  while read -r old new ref; do
    g merge-base --is-ancestor "$old" "$new" || printf 'rewritten=%s\n' "$ref"
  done < "$3"
  drop_incoming
}

expand() { case $1 in '~') printf %s "$HOME" ;; '~/'*) printf '%s/%s' "$HOME" "${1#??}" ;; *) printf %s "$1" ;; esac; }

marker() { cat "$GITDIR/capy-delegate/$1" 2>/dev/null || :; }

# What is in the destination folder: absent, empty, ours (an earlier move of this project),
# clone (a clean clone of the same repository) or blocked:<reason>.
cmd_target() {
  target=$(expand "$1"); project=$2; root_commit=$3
  case $target in /*) ;; *) die "the destination folder must be absolute or start with ~/" ;; esac
  printf 'dir=%s\n' "$target"
  if [ ! -e "$target" ]; then echo target=absent; return; fi
  if [ ! -d "$target" ]; then echo 'target=blocked:it is not a folder'; return; fi
  if [ -z "$(ls -A "$target")" ]; then echo target=empty; return; fi
  # Left half made by an interrupted `prepare`.
  half=$target/.git/capy-delegate
  if [ "$(ls -A "$target")" = .git ] && [ ! -e "$half/phase" ] && [ "$(cat "$half/project" 2>/dev/null || :)" = "$project" ]; then echo target=empty; return; fi
  top=$(git -C "$target" rev-parse --show-toplevel 2>/dev/null || :)
  if [ "$top" != "$(cd "$target" && pwd -P)" ]; then echo 'target=blocked:the folder has other content'; return; fi
  open_repo "$target"
  if [ -n "$(marker project)" ]; then
    if [ "$(marker project)" != "$project" ]; then echo 'target=blocked:it holds a move of another project'; return; fi
    # The same id means the answer to `mark` was lost on the way, so this side never knew.
    if [ "$(marker phase)" = remote ] && [ "$(marker id)" != "${4:-}" ]; then echo "target=blocked:the move $(marker id) is still working there; bring it back first"; return; fi
    echo target=ours; return
  fi
  if ! g cat-file -e "$root_commit^{commit}" 2>/dev/null; then echo 'target=blocked:it is another repository'; return; fi
  if [ -n "$(GIT_OPTIONAL_LOCKS=0 g status --porcelain | head -n 1)" ]; then echo 'target=blocked:that clone has uncommitted changes'; return; fi
  echo target=clone
}

cmd_prepare() {
  state=$(cmd_target "$1" "$2" "$3" "$4") || exit 1
  case $state in *target=blocked:*) die "destination not usable: ${state#*target=blocked:}" ;; esac
  target=$(expand "$1")
  case $state in
    *target=absent | *target=empty)
      mkdir -p "$target/.git/capy-delegate"
      printf '%s\n' "$2" > "$target/.git/capy-delegate/project"
      rm -f "$target/.git/config"
      git init -q --template= --object-format="$5" "$target"
      if [ -s "$6" ]; then cat "$6" >> "$target/.git/config"; fi
      ;;
  esac
  open_repo "$target"
  mkdir -p "$GITDIR/capy-delegate" "$GITDIR/info"
  printf '%s\n' "$2" > "$GITDIR/capy-delegate/project"
  printf '%s\n' "$4" > "$GITDIR/capy-delegate/id"
  printf 'sent\n' > "$GITDIR/capy-delegate/phase"
}

cmd_mark() {
  open_repo "$1"
  mkdir -p "$GITDIR/capy-delegate"
  printf '%s\n' "$2" > "$GITDIR/capy-delegate/phase"
  if [ -n "${3:-}" ]; then rm -f "$GITDIR/capy-delegate/return-note.md"; cp "$3" "$GITDIR/capy-delegate/note.md"; fi
  printf 'gitdir=%s\n' "$GITDIR"
}

cmd_marker() {
  open_repo "$1"
  printf 'id=%s\nphase=%s\ngitdir=%s\n' "$(marker id)" "$(marker phase)" "$GITDIR"
}

# Moves the approved ignored files of $2 into place. A different file already there is kept in
# the backup folder $3.
cmd_place() {
  open_repo "$1"
  # Every destination is checked before anything moves: a folder may be a link to somewhere else,
  # such as the hooks of another repository inside this one.
  (cd "$2" && find . -type f | sed 's/^\.\///') | while IFS= read -r file; do
    case /$file in */.[gG][iI][tT]/*) die "$file belongs to git" ;; esac
    folder=$file
    while case $folder in */*) true ;; *) false ;; esac; do
      folder=${folder%/*}
      [ ! -L "$ROOT/$folder" ] || die "$file cannot be placed: $folder is a link"
      [ ! -e "$ROOT/$folder" ] || [ -d "$ROOT/$folder" ] || die "$file cannot be placed: $folder is not a folder"
    done
  done
  (cd "$2" && find . -type f | sed 's/^\.\///') | while IFS= read -r file; do
    # A rule of this user's own git configuration does not travel: without it the file would be
    # committed on the other side.
    if ! g check-ignore -q -- "$file" && [ -z "$(g ls-files -- ":(literal)$file")" ]; then
      mkdir -p "$COMMON/info"
      printf '/%s\n' "$(printf %s "$file" | sed 's/[][*?\\ !#]/\\&/g')" >> "$COMMON/info/exclude"
    fi
    if [ -L "$ROOT/$file" ] || [ -e "$ROOT/$file" ]; then
      if [ -f "$ROOT/$file" ] && [ ! -L "$ROOT/$file" ] && cmp -s "$2/$file" "$ROOT/$file"; then chmod go-rwx "$ROOT/$file"; continue; fi
      mkdir -p "$3/$(dirname "$file")"
      mv "$ROOT/$file" "$3/$file"
    fi
    mkdir -p "$(dirname "$ROOT/$file")"
    chmod go-rwx "$2/$file"
    mv "$2/$file" "$ROOT/$file"
    printf 'placed=%s\n' "$file"
  done
}

# The address without its user, password and token: https://user:token@host/x?token=y -> https://host/x
clean_url() { sed -E -e 's#^([hH][tT][tT][pP][sS]?://)[^/]*@#\1#' -e 's#^([hH][tT][tT][pP][sS]?://[^?]*)[?].*#\1#' -e 's#^([sS][sS][hH]://[^/:@]*):[^/]*@#\1@#'; }

cmd_config() {
  open_repo "$1"; : > "$2"
  g remote | while IFS= read -r name; do
    url=$(g config "remote.$name.url" | clean_url) || continue
    [ -z "$url" ] || { git config --file "$2" "remote.$name.url" "$url"; git config --file "$2" "remote.$name.fetch" "+refs/heads/*:refs/remotes/$name/*"; }
  done
  g for-each-ref --format='%(refname:short)' refs/heads | while IFS= read -r branch; do
    remote=$(g config "branch.$branch.remote" || :); merge=$(g config "branch.$branch.merge" || :)
    # Only the name of a remote: it can also be an address, with its credentials.
    [ -z "$merge" ] || ! g remote | grep -qxF -e "$remote" || { git config --file "$2" "branch.$branch.remote" "$remote"; git config --file "$2" "branch.$branch.merge" "$merge"; }
  done
}

main() {
  set -eu
  LC_ALL=C GIT_TERMINAL_PROMPT=0
  export LC_ALL GIT_TERMINAL_PROMPT
  unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_NAMESPACE
  command=$1; shift
  case $command in
    state | refs | tips | snapshot | incoming | rewritten | restore | branches | target | prepare | mark | marker | place | config) "cmd_$command" "$@" ;;
    *) die "unknown command $command" ;;
  esac
}
main "$@"; exit
