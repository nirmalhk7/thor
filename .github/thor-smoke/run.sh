#!/usr/bin/env bash
set -euo pipefail
report="$RUNNER_TEMP/thor-smoke-report"
fixtures="$RUNNER_TEMP/thor-smoke-fixtures"
mkdir -p "$report" "$fixtures"
cat > "$fixtures/alpha.html" <<'HTML'
<!doctype html><title>Fixture Alpha</title>
<h1 style="font-size:48px">Fixture Alpha</h1>
<p>spruce needle</p><p>aspen needle</p>
<a href="/response.json" download="thor-site-fixture.json">Download website fixture</a>
HTML
cat > "$fixtures/opener.html" <<'HTML'
<!doctype html><title>Fixture Opener</title>
<h1 style="font-size:48px">Fixture Opener</h1>
<p><a href="/popup.html" target="_blank">Open separate fixture page</a></p>
<p><label>Draft <textarea aria-label="Draft" rows="3" cols="32"></textarea></label></p>
HTML
printf '<title>Fixture Beta</title><h1 style="font-size:48px">Fixture Beta</h1>' > "$fixtures/beta.html"
printf '<title>Fixture Popup</title><h1 style="font-size:48px">Fixture Popup</h1>' > "$fixtures/popup.html"
for title in Zoomfirst Zoomsecond; do
  page=$(printf '%s' "$title" | tr '[:upper:]' '[:lower:]')
  cat > "$fixtures/$page.html" <<HTML
<!doctype html><title>Fixture $title</title>
<h1 style="font-size:48px">Fixture $title</h1>
<button style="width:200px;height:44px">Zoom measurement</button>
HTML
done
printf '{"message":"thor-local-smoke-ok"}\n' > "$fixtures/response.json"
python3 -m http.server 64791 --bind 127.0.0.1 --directory "$fixtures" > "$report/fixture.log" 2>&1 &
server_pid=$!
app="$PWD/dist/cef/Thor.app"
export THOR_DATA_DIR="$RUNNER_TEMP/thor-smoke-profile"
THOR_LOG=debug "$app/Contents/MacOS/Thor" --use-mock-keychain --force-renderer-accessibility > "$report/thor.log" 2>&1 &
app_pid=$!
cleanup() {
  local status=$?
  trap - EXIT
  if kill -0 "$app_pid" 2>/dev/null; then
    kill -TERM "$app_pid" || true
  fi
  kill -TERM "$server_pid" 2>/dev/null || true
  sleep 2
  local process
  while read -r process; do
    [[ -n "$process" ]] && kill -TERM "$process" 2>/dev/null || true
  done < <(pgrep -f "$app/Contents/" || true)
  sleep 1
  while read -r process; do
    [[ -n "$process" ]] && kill -KILL "$process" 2>/dev/null || true
  done < <(pgrep -f "$app/Contents/" || true)
  pgrep -f "$app/Contents/" && status=1
  cat "$report/fixture.log"
  tail -40 "$report/thor.log"
  exit "$status"
}
trap cleanup EXIT
curl --retry 5 --retry-delay 1 --retry-connrefused -fsS http://127.0.0.1:64791/alpha.html > /dev/null
python3 .github/thor-smoke/bridge.py "$app/Contents/MacOS/thor-labs" "$app_pid" | tee "$report/bridge.txt"
ui_status=0
"$RUNNER_TEMP/thor-ui-driver" "$app_pid" "$report" | tee "$report/results.txt" || ui_status=$?
descriptor="$THOR_DATA_DIR/Mcp/connection.json"
for attempt in {1..30}; do
  [[ ! -e "$descriptor" ]] && break
  sleep 0.2
done
test ! -e "$descriptor"
echo "PASS the packaged browser removes its bridge descriptor on quit"
exit "$ui_status"
