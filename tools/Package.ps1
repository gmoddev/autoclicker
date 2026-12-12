param([switch]$Publish)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$Cargo = (Get-Command cargo -ErrorAction Stop).Source
& $Cargo fmt -- --check
if ($LASTEXITCODE -ne 0) { throw 'Formatting checks failed.' }
& $Cargo test --locked -j 1
if ($LASTEXITCODE -ne 0) { throw 'Tests failed.' }
& $Cargo build --locked --release -j 1
if ($LASTEXITCODE -ne 0) { throw 'The release build failed.' }
$Version = ((Get-Content Cargo.toml | Select-String '^version = "([^"]+)"').Matches.Groups[1].Value)
New-Item -ItemType Directory -Path artifacts -Force | Out-Null
Copy-Item -LiteralPath 'target\release\PulseClick.exe' -Destination 'artifacts\PulseClick.exe' -Force
Copy-Item -LiteralPath 'target\release\PulseClick.exe' -Destination 'artifacts\PulseClickSetup.exe' -Force
Copy-Item -LiteralPath 'README.md','PERFORMANCE.md','RELEASE_NOTES.md' -Destination 'artifacts' -Force
Copy-Item -LiteralPath 'docs' -Destination 'artifacts' -Recurse -Force
Compress-Archive -LiteralPath 'artifacts\PulseClick.exe','artifacts\README.md','artifacts\PERFORMANCE.md','artifacts\RELEASE_NOTES.md','artifacts\docs' -DestinationPath 'artifacts\PulseClick-Windows-x64.zip' -Force
$Images = 'PulseClick.exe','PulseClickSetup.exe','PulseClick-Windows-x64.zip'
$Hashes = foreach ($Name in $Images) {
    $Hash = Get-FileHash -LiteralPath (Join-Path artifacts $Name) -Algorithm SHA256
    '{0}  {1}' -f $Hash.Hash.ToLowerInvariant(), $Name
}
$Hashes | Set-Content -LiteralPath 'artifacts\SHA256SUMS.txt' -Encoding ascii
if ($Publish) {
    & git diff --quiet
    if ($LASTEXITCODE -ne 0) { throw 'Commit source changes before publishing.' }
    & git diff --cached --quiet
    if ($LASTEXITCODE -ne 0) { throw 'Commit staged changes before publishing.' }
    & git rev-parse --verify "refs/tags/v$Version" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "Create and push the v$Version tag before publishing." }
    $HeadCommit = & git rev-parse HEAD
    $TagCommit = & git rev-list -n 1 "v$Version"
    if ($HeadCommit -ne $TagCommit) { throw 'The release tag must point to the current commit.' }
    & gh release create "v$Version" --repo gmoddev/autoclicker --verify-tag --title "PulseClick $Version" --notes-file RELEASE_NOTES.md 'artifacts\PulseClick.exe' 'artifacts\PulseClickSetup.exe' 'artifacts\PulseClick-Windows-x64.zip' 'artifacts\SHA256SUMS.txt'
    if ($LASTEXITCODE -ne 0) { throw 'Release publishing failed.' }
}
Write-Output "[PulseClick:Package] Version $Version is ready in artifacts."
