[CmdletBinding()]
param(
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"

$repoRoot = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = [System.IO.Path]::Combine($repoRoot, "fixtures", "generated")
}
$targetRoot = [System.IO.Path]::GetFullPath($OutDir)

# Guard against accidental traversal or deletion outside fixtures\generated
$expectedSuffix = [System.IO.Path]::Combine("fixtures", "generated")
if (-not $targetRoot.EndsWith($expectedSuffix, [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Refusing to clean unexpected fixture output path: $targetRoot"
}

function Remove-ReparsePointsAndDirectory {
    param([string]$RootPath)

    if (-not [System.IO.Directory]::Exists($RootPath)) {
        return
    }

    $rootAttr = [System.IO.File]::GetAttributes($RootPath)
    if (($rootAttr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
        [System.IO.Directory]::Delete($RootPath, $false)
        return
    }

    # CRITICAL CLEANUP SAFETY:
    # Enumerate and unlink ALL ReparsePoint directories/files BEFORE any recursive removal
    # so junctions pointing outside (e.g. escape -> ../..) are NEVER traversed.
    $stack = New-Object 'System.Collections.Generic.Stack[string]'
    $stack.Push($RootPath)

    while ($stack.Count -gt 0) {
        $current = $stack.Pop()

        foreach ($file in [System.IO.Directory]::GetFiles($current)) {
            $attr = [System.IO.File]::GetAttributes($file)
            if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
                [System.IO.File]::Delete($file)
            }
        }

        foreach ($sub in [System.IO.Directory]::GetDirectories($current)) {
            $attr = [System.IO.File]::GetAttributes($sub)
            if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
                # Unlink junction / directory symlink directly without descending into target
                try {
                    [System.IO.Directory]::Delete($sub, $false)
                } catch {
                    [System.IO.File]::Delete($sub)
                }
            } else {
                $stack.Push($sub)
            }
        }
    }

    # Verify zero reparse points remain before calling recursive delete
    $verifyStack = New-Object 'System.Collections.Generic.Stack[string]'
    $verifyStack.Push($RootPath)
    while ($verifyStack.Count -gt 0) {
        $cur = $verifyStack.Pop()
        foreach ($sub in [System.IO.Directory]::GetDirectories($cur)) {
            $attr = [System.IO.File]::GetAttributes($sub)
            if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw "ReparsePoint still present before recursive delete: $sub"
            }
            $verifyStack.Push($sub)
        }
    }

    Remove-Item -LiteralPath $RootPath -Recurse -Force
}

Remove-ReparsePointsAndDirectory -RootPath $targetRoot
[System.IO.Directory]::CreateDirectory($targetRoot) | Out-Null

# Deterministic seeded PRNG (zero PII)
$rng = New-Object System.Random(13374242)
$patternPool = New-Object byte[] 4096
for ($i = 0; $i -lt $patternPool.Length; $i++) {
    $patternPool[$i] = [byte]($rng.Next(32, 127))
}

function Write-DeterministicFile {
    param(
        [string]$Path,
        [int]$Size
    )
    if ($Size -le 0) {
        [System.IO.File]::WriteAllBytes($Path, [byte[]]@())
        return
    }
    $buf = New-Object byte[] $Size
    $offset = $rng.Next(0, $patternPool.Length - 1)
    $remaining = $Size
    $dest = 0
    while ($remaining -gt 0) {
        $chunk = [Math]::Min($remaining, $patternPool.Length - $offset)
        [System.Array]::Copy($patternPool, $offset, $buf, $dest, $chunk)
        $dest += $chunk
        $remaining -= $chunk
        $offset = 0
    }
    [System.IO.File]::WriteAllBytes($Path, $buf)
}

# 1. large-tree/ (>= 25 levels deep, >= 2,500 synthetic files)
$largeRoot = Join-Path $targetRoot "large-tree"
[System.IO.Directory]::CreateDirectory($largeRoot) | Out-Null

$fileCount = 0
$deepCursor = $largeRoot
for ($lvl = 1; $lvl -le 28; $lvl++) {
    $seg = ("level-{0:D2}" -f $lvl)
    $deepCursor = Join-Path $deepCursor $seg
    [System.IO.Directory]::CreateDirectory($deepCursor) | Out-Null
    for ($k = 1; $k -le 4; $k++) {
        $fPath = Join-Path $deepCursor ("deep-{0:D2}-{1:D2}.dat" -f $lvl, $k)
        Write-DeterministicFile -Path $fPath -Size ($rng.Next(128, 2048))
        $fileCount++
    }
}

for ($b = 1; $b -le 25; $b++) {
    $bucketDir = Join-Path $largeRoot ("bucket-{0:D2}" -f $b)
    [System.IO.Directory]::CreateDirectory($bucketDir) | Out-Null
    for ($s = 1; $s -le 5; $s++) {
        $subDir = Join-Path $bucketDir ("sub-{0:D2}" -f $s)
        [System.IO.Directory]::CreateDirectory($subDir) | Out-Null
        for ($f = 1; $f -le 20; $f++) {
            $fPath = Join-Path $subDir ("item-{0:D2}.bin" -f $f)
            Write-DeterministicFile -Path $fPath -Size ($rng.Next(64, 1536))
            $fileCount++
        }
    }
}

# 2. symlink-tree/ (junctions + root-escape + symlink loop if privileged + manifest.txt)
$symlinkRoot = Join-Path $targetRoot "symlink-tree"
[System.IO.Directory]::CreateDirectory($symlinkRoot) | Out-Null

$realA = Join-Path $symlinkRoot "real-a"
$realANested = Join-Path $realA "nested"
$realB = Join-Path $symlinkRoot "real-b"
[System.IO.Directory]::CreateDirectory($realANested) | Out-Null
[System.IO.Directory]::CreateDirectory($realB) | Out-Null
[System.IO.File]::WriteAllText((Join-Path $realA "alpha.txt"), "alpha payload`n", [System.Text.UTF8Encoding]::new($false))
[System.IO.File]::WriteAllText((Join-Path $realANested "beta.txt"), "beta payload`n", [System.Text.UTF8Encoding]::new($false))
[System.IO.File]::WriteAllText((Join-Path $realB "gamma.txt"), "gamma payload`n", [System.Text.UTF8Encoding]::new($false))

$manifestLines = New-Object 'System.Collections.Generic.List[string]'
$manifestLines.Add("# CaelDir synthetic symlink-tree manifest (generated deterministically)")
$manifestLines.Add("real-a/: real directory")
$manifestLines.Add("real-b/: real directory")

$isWindowsOs = ([System.IO.Path]::DirectorySeparatorChar -eq '\')
$siblingLink = Join-Path $symlinkRoot "link-to-a"
$escapeLink = Join-Path $symlinkRoot "escape"
$loopDir = Join-Path $symlinkRoot "loop"
[System.IO.Directory]::CreateDirectory($loopDir) | Out-Null
$loopStatus = "skipped_unprivileged"

if ($isWindowsOs) {
    $outSibling = cmd /c mklink /J "`"$siblingLink`"" "`"$realA`"" 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to create sibling junction link-to-a: $outSibling"
    }
    $manifestLines.Add("link-to-a/: directory junction -> real-a")

    Push-Location $symlinkRoot
    try {
        $outEscape = cmd /c mklink /J escape "..\.." 2>&1
        if ($LASTEXITCODE -ne 0) {
            throw "Failed to create root-escape junction escape -> ..\..: $outEscape"
        }
    } finally {
        Pop-Location
    }
    $manifestLines.Add("escape/: directory junction -> ..\.. (root escape outside symlink-tree)")

    Push-Location $loopDir
    $prevEap = $ErrorActionPreference
    try {
        $ErrorActionPreference = "Continue"
        $null = cmd /c "mklink /D a b >nul 2>&1"
        $rcA = $LASTEXITCODE
        $null = cmd /c "mklink /D b a >nul 2>&1"
        $rcB = $LASTEXITCODE
        if ($rcA -eq 0 -and $rcB -eq 0) {
            $loopStatus = "created"
            $manifestLines.Add("loop/a/: directory symlink -> b")
            $manifestLines.Add("loop/b/: directory symlink -> a")
        } else {
            foreach ($cand in @((Join-Path $loopDir "a"), (Join-Path $loopDir "b"))) {
                if ([System.IO.Directory]::Exists($cand)) {
                    [System.IO.Directory]::Delete($cand, $false)
                }
            }
            Write-Host "INFO: SymbolicLink privilege unavailable; skipping directory symlink loop a -> b -> a."
            $manifestLines.Add("loop/: symlink loop a -> b -> a skipped (SymbolicLink privilege unavailable)")
        }
    } finally {
        $ErrorActionPreference = $prevEap
        Pop-Location
    }
} else {
    & ln -s "real-a" $siblingLink
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to create sibling symlink link-to-a"
    }
    $manifestLines.Add("link-to-a/: symlink -> real-a")

    & ln -s "../.." $escapeLink
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to create root-escape symlink escape -> ../.."
    }
    $manifestLines.Add("escape/: symlink -> ../.. (root escape outside symlink-tree)")

    $loopA = Join-Path $loopDir "a"
    $loopB = Join-Path $loopDir "b"
    & ln -s "b" $loopA
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to create loop symlink a -> b"
    }
    & ln -s "a" $loopB
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to create loop symlink b -> a"
    }
    $loopStatus = "created"
    $manifestLines.Add("loop/a/: symlink -> b")
    $manifestLines.Add("loop/b/: symlink -> a")
}
$manifestLines.Add("symlink_loop_status=$loopStatus")
[System.IO.File]::WriteAllLines((Join-Path $symlinkRoot "manifest.txt"), $manifestLines, [System.Text.UTF8Encoding]::new($false))

# 3. hostile-names/
$hostileRoot = Join-Path $targetRoot "hostile-names"
[System.IO.Directory]::CreateDirectory($hostileRoot) | Out-Null

$spaceSub = Join-Path $hostileRoot "dir with spaces"
$dotSub = Join-Path $hostileRoot "..hidden-dir"
[System.IO.Directory]::CreateDirectory($spaceSub) | Out-Null
[System.IO.Directory]::CreateDirectory($dotSub) | Out-Null

$utf8NoBom = [System.Text.UTF8Encoding]::new($false)
$hostileTextFiles = @(
    "space file.txt",
    ([System.IO.Path]::Combine("dir with spaces", "nested file.dat")),
    "hash#file.txt",
    "#leading-hash.txt",
    "percent%20file.txt",
    "100%test.txt",
    "user@host.txt",
    "@at-prefix.txt",
    "..dotdot-prefix.txt",
    ([System.IO.Path]::Combine("..hidden-dir", "inside.txt")),
    "Makefile",
    "README",
    "noext"
)

foreach ($rel in $hostileTextFiles) {
    $full = Join-Path $hostileRoot $rel
    [System.IO.File]::WriteAllText($full, "synthetic content for $rel`n", $utf8NoBom)
}

# Zero-byte files
[System.IO.File]::WriteAllBytes((Join-Path $hostileRoot "empty.bin"), [byte[]]@())
[System.IO.File]::WriteAllBytes((Join-Path $hostileRoot "zero-byte"), [byte[]]@())

# CRLF + UTF-8 BOM file
$bom = [byte[]](0xEF, 0xBB, 0xBF)
$crlfText = "line-one`r`nline-two`r`nline-three`r`n"
$crlfBytes = $utf8NoBom.GetBytes($crlfText)
$combined = New-Object byte[] ($bom.Length + $crlfBytes.Length)
[System.Array]::Copy($bom, 0, $combined, 0, $bom.Length)
[System.Array]::Copy($crlfBytes, 0, $combined, $bom.Length, $crlfBytes.Length)
[System.IO.File]::WriteAllBytes((Join-Path $hostileRoot "crlf-bom.txt"), $combined)

# bidi-manifest.json (constructed with [char] escapes so source contains no raw BiDi controls)
$rlo = [string][char]0x202E
$lri = [string][char]0x2066
$rli = [string][char]0x2067
$fsi = [string][char]0x2068
$pdi = [string][char]0x2069
$rlm = [string][char]0x200F
$alm = [string][char]0x061C

$bidiCases = @(
    @{ id = "rlo-spoof"; label = ("invoice_" + $rlo + "cod.exe") },
    @{ id = "isolate-rli"; label = ($rli + "secret_dir" + $pdi + "/readme.txt") },
    @{ id = "isolate-lri"; label = ($lri + "left" + $pdi + "_" + $fsi + "auto" + $pdi) },
    @{ id = "marks-rlm-alm"; label = ("dir" + $rlm + "_sub" + $alm + ".log") }
)
$bidiManifest = @{
    description = "Synthetic BiDi control test payloads for CaelDir"
    cases = $bidiCases
} | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText((Join-Path $hostileRoot "bidi-manifest.json"), $bidiManifest + "`n", $utf8NoBom)

Write-Output "Generated CaelDir fixtures in $targetRoot (large-tree: 28 levels deep, $fileCount files; symlink-tree: loop=$loopStatus; hostile-names: $($hostileTextFiles.Count + 4) items)"
