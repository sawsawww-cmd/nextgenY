[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$env:PATHEXT = '.COM;.EXE;.BAT;.CMD'
$project = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $project
try {
    $metadata = (& cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc --manifest-path src-tauri/Cargo.toml) | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or -not $metadata.packages) { throw 'Could not enumerate Rust licenses.' }
    $rust = foreach ($crate in $metadata.packages) {
        $license = if ($crate.license) { $crate.license } elseif ($crate.license_file) { "SEE $($crate.license_file)" } else { 'UNSPECIFIED' }
        [pscustomobject]@{ ecosystem='cargo'; name=$crate.name; version=$crate.version; license=$license }
    }
    $node = @'
const fs = require("node:fs");
const lock = JSON.parse(fs.readFileSync("package-lock.json", "utf8"));
const results = [];
for (const [path, dependency] of Object.entries(lock.packages)) {
    if (!path || dependency.dev) continue;
    const file = path + "/package.json";
    if (!fs.existsSync(file)) continue;
    const pkg = JSON.parse(fs.readFileSync(file, "utf8"));
    const license = typeof pkg.license === "string" ? pkg.license : pkg.license?.type || "UNSPECIFIED";
    results.push({ ecosystem: "npm", name: pkg.name, version: pkg.version, license });
}
console.log(JSON.stringify(results));
'@ | node.exe --input-type=commonjs - | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Could not enumerate npm licenses.' }
    $report = @($rust) + @($node) | Sort-Object ecosystem,name,version -Unique
    $directory = Join-Path $project 'artifacts'
    New-Item -ItemType Directory -Path $directory -Force | Out-Null
    $report | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $directory 'dependency-licenses.json') -Encoding UTF8
    if ($report | Where-Object license -EQ 'UNSPECIFIED') { Write-Warning 'Some dependency manifests need manual license review.' }
    "Wrote $($report.Count) dependency license records."
} finally { Pop-Location }
