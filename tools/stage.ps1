<#
  Put the payload named in dist.list into a folder.

  One copier for every destination there is: a test machine, and the download
  (release.yml). build.rs reads the same list from the Rust side for the dev
  build. When something new has to travel, it is added
  to dist.list and it reaches all of them at once — the arrangement that made a
  forgotten copy possible is the one this replaces.

    -Dest      where to stage into (created if absent)
    -Package   also carry the [package] section (the download; not the dev machine)
    -Exe       an exe to place at the root of it, as SHIKISHA-TERM.exe whatever
               it was called (the name everything that starts it looks for)
    -From      an installed copy to take what the app reads beside itself from,
               instead of this checkout: a check of what people run then runs
               with what they have, and a file missing there stops it here.
               [package] still comes from the checkout -- the app reads none
               of it, and an installed desks/ holds the person's own desks
#>
param(
    [Parameter(Mandatory)][string]$Dest,
    [switch]$Package,
    [string]$Exe,
    [string]$From
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$list = Join-Path $root 'dist.list'
if (-not (Test-Path $list)) { throw "dist.list is missing at $list" }

# Read it into sections. Deliberately dumb parsing: this file is read by a Rust
# build script too, and a format that needs a library on both sides is a format
# that will disagree with itself one day.
$section = ''
$want = @{ 'beside-exe' = @(); 'beside-exe-flat' = @(); 'package' = @() }
foreach ($line in Get-Content $list -Encoding UTF8) {
    $t = $line.Trim()
    if ($t -eq '' -or $t.StartsWith('#')) { continue }
    if ($t -match '^\[(.+)\]$') { $section = $Matches[1]; continue }
    if ($want.ContainsKey($section)) { $want[$section] += $t }
}

$sections = @('beside-exe', 'beside-exe-flat')
if ($Package) { $sections += 'package' }

New-Item -ItemType Directory -Force $Dest | Out-Null
if ($From -and -not (Test-Path $From)) { throw "no installed copy at $From" }

$staged = 0
foreach ($s in $sections) {
    foreach ($pattern in $want[$s]) {
        $recurse = $pattern.EndsWith('/**')
        $rel = if ($recurse) { $pattern.Substring(0, $pattern.Length - 3) } else { $pattern }
        # From an installed copy, what the app reads is where the app finds
        # it: beside the exe, the flat files at its root
        $installed = $From -and $s -ne 'package'
        $src = if (-not $installed) { Join-Path $root ($rel -replace '/', '\') }
               elseif ($s -eq 'beside-exe-flat') { Join-Path $From (Split-Path $rel -Leaf) }
               else { Join-Path $From ($rel -replace '/', '\') }
        # beside-exe-flat drops the folder the file came from: it has to end up
        # next to the executable itself, because that is the only place Windows
        # looks (conpty.dll). Everywhere else keeps the shape it is written in.
        $sub = if ($s -eq 'beside-exe-flat') { '' } else { Split-Path $rel -Parent }
        $to  = if ($sub) { Join-Path $Dest $sub } else { $Dest }

        if ($recurse) {
            if (-not (Test-Path $src)) {
                if ($installed) { throw "the installed copy at $From has no $pattern" }
                Write-Host "  (absent, skipped) $pattern"; continue
            }
            New-Item -ItemType Directory -Force (Join-Path $Dest $rel) | Out-Null
            Copy-Item "$src\*" (Join-Path $Dest $rel) -Recurse -Force
            $staged++
            continue
        }
        $hits = @(Get-ChildItem $src -File -ErrorAction SilentlyContinue)
        if ($hits.Count -eq 0) {
            if ($installed) { throw "the installed copy at $From has no $pattern" }
            Write-Host "  (nothing matched, skipped) $pattern"; continue
        }
        New-Item -ItemType Directory -Force $to | Out-Null
        # A file already there with the same bytes is left alone. The running
        # app holds some of these open (conpty.dll, OpenConsole.exe), and
        # writing the same bytes over a file in use fails the whole staging
        # for nothing -- the version in place is the version wanted
        $hits | ForEach-Object {
            $dst = Join-Path $to $_.Name
            $same = (Test-Path $dst) -and ((Get-Item $dst).Length -eq $_.Length) -and
                ((Get-FileHash $dst).Hash -eq (Get-FileHash $_.FullName).Hash)
            if (-not $same) { Copy-Item $_.FullName $dst -Force }
        }
        $staged += $hits.Count
    }
}
# The names of the exe's functions travel with the exe they were made from
# (crates/core/src/bin/names.rs): they name where a part of the app stopped,
# and the names of another build are worse than none. Only a release build
# has them; release.yml checks the download carries them
if ($Exe) {
    $names = [System.IO.Path]::ChangeExtension($Exe, 'names')
    if (Test-Path $names) { Copy-Item $names (Join-Path $Dest 'SHIKISHA-TERM.names') -Force; $staged++ }
    else { Write-Host "  (absent, skipped) the names of the exe's functions" }
}
# The exe last: a folder with an exe in it is taken for a staged one, so it
# only gets one once everything beside it is there
if ($Exe) { Copy-Item $Exe (Join-Path $Dest 'SHIKISHA-TERM.exe') -Force }
Write-Host "staged $staged item(s) into $Dest"
