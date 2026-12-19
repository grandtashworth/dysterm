#!/usr/bin/env bash
# Drive the real window on a virtual display, with a real keyboard and mouse as
# far as the program can tell. Needs: Xvfb openbox xdotool xclip vim.
#
#   tests/window.sh path/to/dysterm [directory-for-screenshots]
#
# Never uses the display you are sitting at.
set -uo pipefail
bin=$(realpath "$1")
shots=${2:+$(realpath "$2")}
work=$(mktemp -d)
export DISPLAY=:97 XDG_CONFIG_HOME=$work/config XDG_CACHE_HOME=$work/cache HOME=$work SHELL=/bin/bash
unset WAYLAND_DISPLAY WAYLAND_SOCKET
mkdir -p "$XDG_CONFIG_HOME/dysterm"
cat > "$work/.bashrc" <<'RC'
PS1='tower$ '
RC
failed=0
pids=()
cleanup() { kill "${pids[@]}" 2>/dev/null; wait 2>/dev/null; rm -rf "$work"; }
trap cleanup EXIT

ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1: $2"; failed=1; }
is() { if [ "$2" = "$3" ]; then ok "$1"; else bad "$1" "wanted [$3], got [$2]"; fi; }
# Wait up to five seconds for a command to succeed.
until_true() { for _ in $(seq 50); do "$@" >/dev/null 2>&1 && return 0; sleep 0.1; done; return 1; }
shot() { [ -n "$shots" ] && import -window root "$shots/$1.png"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.15; }
# Type a command line and press Enter.
run() { xdotool type --delay 8 "$1"; key Return; }
# The contents of a file the shell in the window was asked to write.
got() { until_true test -s "$work/$1"; cat "$work/$1" 2>/dev/null; }

Xvfb "$DISPLAY" -screen 0 1280x800x24 >/dev/null 2>&1 & pids+=($!)
until_true xdpyinfo || { echo "no virtual display"; exit 2; }
openbox >/dev/null 2>&1 & pids+=($!)
sleep 0.5

cd "$work" || exit 2
"$bin" 2>"$work/log" & app=$!; pids+=("$app")
win=$(timeout 20 xdotool search --sync --onlyvisible --class dysterm | head -1)
[ -n "$win" ] || { echo "no window opened"; cat "$work/log"; exit 1; }
xdotool windowactivate --sync "$win"
sleep 1

run 'echo "$TERM $COLORTERM $TERM_PROGRAM" > env'
is "environment" "$(got env)" "xterm-256color truecolor dysterm"

run "printf '%s' 'a|b {c} ~\$x \"q\"' > punct"
is "punctuation" "$(got punct)" 'a|b {c} ~$x "q"'

run 'sleep 60; echo status $? > int'
sleep 0.4; key ctrl+c
run 'echo $? > int'
is "ctrl+c interrupts" "$(got int)" "130"

run 'echo one > hist'; got hist >/dev/null; rm -f hist; key Up Return
is "arrow keys reach the shell" "$(got hist)" "one"

run 'stty size > size1'
before=$(got size1)
xdotool windowsize --sync "$win" 900 500; sleep 0.6
run 'stty size > size2'
after=$(got size2)
read -r r1 c1 <<<"$before"; read -r r2 c2 <<<"$after"
if [ "${r2:-0}" -gt 5 ] && [ "$r2" -lt "$r1" ] && [ "$c2" -lt "$c1" ]; then ok "resize ($before to $after)"
else bad "resize" "$before to $after"; fi
xdotool windowsize --sync "$win" 1100 700; sleep 0.6

run 'tty > tab1'; got tab1 >/dev/null
run 'cd /usr'; key ctrl+shift+t; sleep 0.6
run "tty > $work/tab2; pwd > $work/where"
if [ -n "$(got tab2)" ] && [ "$(got tab2)" != "$(got tab1)" ]; then ok "a new tab is a new terminal"; else bad "new tab" "$(got tab2)"; fi
is "a new tab opens in the same directory" "$(got where)" "/usr"
shot tabs
key alt+1; run "cd $work; tty > back"
is "alt+1 goes back" "$(got back)" "$(got tab1)"
key ctrl+Next; run "tty > $work/next"
is "ctrl+page down goes on" "$(got next)" "$(got tab2)"
run 'exit'; sleep 0.4
run 'tty > left'
is "leaving a shell closes its tab" "$(got left)" "$(got tab1)"

# A word in the middle of a full screen, so the click goes through the curve.
run "clear; for i in \$(seq 40); do echo 'alpha bravo charlie delta echo foxtrot golf hotel india'; done"
sleep 0.5
eval "$(xdotool getwindowgeometry --shell "$win")"
double() { xdotool mousemove $((X + $1)) $((Y + 330)) click --repeat 2 --delay 60 1; sleep 0.5; xclip -o -selection primary 2>/dev/null; }
is "double click on a gap takes only the gap" "$(double 250)" " "
word=$(double 210)
is "double click selects the word under the pointer" "$word" "charlie"
shot selection
key ctrl+shift+c
is "copy" "$(xclip -o -selection clipboard 2>/dev/null)" "$word"
printf 'echo pasted > paste\necho no > ran' | xclip -selection clipboard
key ctrl+shift+v; sleep 0.3
[ -e ran ] && bad "bracketed paste" "pasted lines ran by themselves" || ok "pasted lines wait for Enter"
key ctrl+c

run "printf '\\033]52;c;%s\\a' \"\$(printf fromprogram | base64)\""; sleep 0.4
is "a program can set the clipboard" "$(xclip -o -selection clipboard 2>/dev/null)" "fromprogram"
run "printf '\\033]0;a title\\a'; sleep 1"; sleep 0.5
case "$(xdotool getwindowname "$win")" in "a title"*) ok "title" ;; *) bad "title" "$(xdotool getwindowname "$win")" ;; esac
sleep 0.8

# Vim gets the mouse, and the right cell.
seq 1 100 > lines
run 'vim -u NONE -N -c "set mouse=a ttymouse=sgr" lines'; sleep 0.8
xdotool mousemove $((X + 120)) $((Y + 330)) click 1; sleep 0.3
xdotool type ':call writefile([getline("."), line("w0")+0], "clicked") | qa!'; key Return
line=$(got clicked | head -1)
if [ "${line:-0}" -gt 3 ] && [ "$line" -lt 25 ]; then ok "vim hears the mouse (line $line)"; else bad "vim mouse" "$line"; fi

# The service panel changes settings and writes them down.
key ctrl+shift+p; sleep 0.3; shot panel
key Right Right; key s; sleep 0.4; key Escape
is "the panel saves" "$(grep -E '^level' "$XDG_CONFIG_HOME/dysterm/dysterm.toml")" "level = 6"
run 'echo typed > after'
is "closing the panel gives the keyboard back" "$(got after)" "typed"

# Editing the file changes a running window.
run 'stty size > big1'; got big1 >/dev/null
sed -i 's/^size = .*/size = 22.0/' "$XDG_CONFIG_HOME/dysterm/dysterm.toml"; sleep 1.8
run 'stty size > big2'
[ "$(got big2 | cut -d' ' -f2)" -lt "$(got big1 | cut -d' ' -f2)" ] && ok "config reloads live" || bad "config reload" "$(got big1) to $(got big2)"
echo 'nonsense = [' >> "$XDG_CONFIG_HOME/dysterm/dysterm.toml"; sleep 1.5
run 'echo alive > broken'
is "a broken config does not stop it" "$(got broken)" "alive"

run 'exit'
for _ in $(seq 30); do kill -0 "$app" 2>/dev/null || break; sleep 0.1; done
if kill -0 "$app" 2>/dev/null; then bad "exit" "still running"; else wait "$app"; is "leaving the last shell closes the window" "$?" "0"; fi
grep -iE 'panic|validation' "$work/log" && bad "log" "see above"

[ $failed = 0 ] && echo "all good" || { echo "--- log"; cat "$work/log"; }
exit $failed
