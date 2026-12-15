# Asks the real Claude Code, without a login, the same things the Agency tab asks it.
# It never signs in and never sends a prompt anywhere.
$ErrorActionPreference = "Continue"
$bad = 0
function Check($ok, $what) { if ($ok) { "ok    $what" } else { "FAIL  $what"; $script:bad++ } }
npm install -g "@anthropic-ai/claude-code" 2>&1 | Select-Object -Last 2
$npm = (npm prefix -g).Trim()
$places = "$npm\node_modules\@anthropic-ai\claude-code\bin\claude.exe", "$env:USERPROFILE\.local\bin\claude.exe"
$claude = $places | Where-Object { Test-Path $_ } | Select-Object -First 1
Check ($null -ne $claude) "claude.exe is where Island looks"
if (-not $claude) { Get-ChildItem "$npm\node_modules\@anthropic-ai\claude-code" -Recurse -Depth 2 | Select-Object FullName; exit 1 }
& $claude --version
$list = (& $claude agents --json --all) -join "`n"
Check ($list.Trim().StartsWith("[")) "agents --json --all gives a list: $list"
$help = (& $claude --help) -join "`n"
foreach ($o in "--bg", "--name", "--worktree", "--settings", "--add-dir", "--strict-mcp-config", "--no-session-persistence", "--system-prompt") {
  Check ($help.Contains($o)) "it knows $o"
}
$p = Join-Path $env:RUNNER_TEMP "trust"; New-Item -ItemType Directory -Force $p | Out-Null; Set-Location $p
git init -q; "a" | Out-File a.txt; git add .; git -c user.name=t -c user.email=t@example.com commit -qm a
$said = ("" | & $claude --bg --name "Test 1" -- "say hi" 2>&1) -join "`n"
"`n--bg in a new folder says: $said"
foreach ($verb in "attach", "stop", "rm") { "$verb says: " + ((("" | & $claude $verb 0000abcd 2>&1) -join " ") -replace "\s+", " ") }
"$bad failed"; exit $bad
