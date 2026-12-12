param(
    [string]$Baseline = '3686c4ca',
    [string]$Candidate = '551813b9',
    [string]$OutputRoot = '_mesonbuild/performance-lab',
    [string]$TargetDir = '_mesonbuild/target',
    [switch]$Explore500k
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
Push-Location $repo
try {
    $root = New-Item -ItemType Directory -Force $OutputRoot
    $run = New-Item -ItemType Directory (Join-Path $root.FullName ([guid]::NewGuid().ToString('N')))
    $target = [IO.Path]::GetFullPath((Join-Path $repo $TargetDir))
    if ([IO.Path]::IsPathRooted($TargetDir)) { $target = $TargetDir }
    $versions = @{}
    foreach ($label in @('baseline','candidate')) {
        $ref = if ($label -eq 'baseline') { $Baseline } else { $Candidate }
        $commit = git rev-parse --verify "$ref^{commit}"
        if ($LASTEXITCODE) { throw "Invalid revision $ref" }
        $versions[$label] = $commit
        $archive = Join-Path $run.FullName "$label.zip"
        $source = Join-Path $run.FullName $label
        git archive --format=zip "--output=$archive" $commit
        if ($LASTEXITCODE) { throw "Unable to archive $commit" }
        Expand-Archive -LiteralPath $archive -DestinationPath $source
        $store = Join-Path $source 'crates/rnote-engine/src/store'
        Copy-Item (Join-Path $PSScriptRoot 'benchmark.rs') (Join-Path $store 'performance_lab.rs')
        Add-Content (Join-Path $store 'mod.rs') "`n#[cfg(test)]`nmod performance_lab;"

        $manifest = Join-Path $source 'Cargo.toml'
        $messages = Join-Path $run.FullName "$label-build.jsonl"
        cargo test --no-run --locked --offline --release -p rnote-engine --lib --manifest-path $manifest --target-dir $target --message-format=json > $messages
        if ($LASTEXITCODE) { throw "Release build failed for $label; see $messages" }
        $testBinaries = @(Get-Content $messages | ForEach-Object { ConvertFrom-Json $_ } |
            Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'rnote_engine' -and $_.profile.test -and $_.executable })
        if ($testBinaries.Count -ne 1) { throw "Expected one engine test executable for $label" }
        Copy-Item -LiteralPath $testBinaries[0].executable -Destination (Join-Path $run.FullName "$label.exe")
    }
    $versions | ConvertTo-Json | Set-Content (Join-Path $run.FullName 'versions.json') -Encoding utf8
    rustc -vV | Set-Content (Join-Path $run.FullName 'rustc.txt')
    $extra = @(if ($Explore500k) { '--explore-500k' })
    Write-Output "Artifacts and samples: $($run.FullName)"
    python (Join-Path $PSScriptRoot 'sample.py') $run.FullName @extra
    if ($LASTEXITCODE) { throw 'Lab sampling failed' }
} finally {
    Pop-Location
}
