# Codes for the cases, written before the program starts.
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" && touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
codes=$XDG_CONFIG_HOME/ShellWiz/short-codes.json
cat >"$codes" <<'JSON'
{"codes": [
  {"code": ";mail", "text": "someone@example.org"},
  {"code": ";hi", "text": "Hello {cursor},\nBest regards"},
  {"code": ";now", "text": "{date} {time}"},
  {"code": ";clip", "text": "[{clipboard}]"}
]}
JSON
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: got '$1'"; }
