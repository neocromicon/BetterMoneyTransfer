param(
    [string]$CMake = "cmake"
)

$ErrorActionPreference = 'Stop'

function Invoke-Checked {
    param(
        [string]$Exe,
        [string[]]$Arguments
    )

    & $Exe @Arguments

    if ($LASTEXITCODE -ne 0) {
        throw "$Exe failed with exit code $LASTEXITCODE"
    }
}

$root = $PSScriptRoot
$work = Join-Path $root '_build'
$source = Join-Path $work 'minhook-src'
$project = Join-Path $work 'minhook-project'
$binary = Join-Path $work 'minhook-build'
$dist = Join-Path $root 'dist'

$commit = '9fbd087432700d73fc571118d6a9697a36443d88'

Push-Location $root

try {
    foreach ($dir in @($work, $project, $dist)) {
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
    }

    Get-Command git -ErrorAction Stop | Out-Null
    Get-Command cargo -ErrorAction Stop | Out-Null

    if (!(Get-Command $CMake -ErrorAction SilentlyContinue)) {
        $vswhere = Join-Path ${env:ProgramFiles(x86)} `
            'Microsoft Visual Studio\Installer\vswhere.exe'

        if (Test-Path $vswhere) {
            $vs = & $vswhere -latest -products '*' `
                -property installationPath

            $CMake = Join-Path $vs `
                'Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe'
        }
    }

    Get-Command $CMake -ErrorAction Stop | Out-Null

    if (!(Test-Path "$source\.git")) {
        Invoke-Checked git @(
            'clone',
            '--no-checkout',
            'https://github.com/TsudaKageyu/minhook.git',
            $source
        )
    }

    Invoke-Checked git @(
        '-C', $source, 'checkout', '--detach', $commit
    )

    $actual = (& git -C $source rev-parse HEAD).Trim()

    if ($LASTEXITCODE -ne 0 -or $actual -ne $commit) {
        throw 'Unexpected MinHook revision.'
    }

    if (& git -C $source status --porcelain) {
        throw 'MinHook source directory contains local changes.'
    }

    $cmakeText = @"
cmake_minimum_required(VERSION 3.21)
project(BMTMinHook LANGUAGES C)

set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded")

add_library(minhook STATIC
    "../minhook-src/src/buffer.c"
    "../minhook-src/src/hook.c"
    "../minhook-src/src/trampoline.c"
    "../minhook-src/src/hde/hde64.c"
)

target_include_directories(minhook PUBLIC
    "../minhook-src/include"
)
"@

    [IO.File]::WriteAllText(
        "$project\CMakeLists.txt",
        $cmakeText
    )

    Invoke-Checked $CMake @(
        '-S', $project,
        '-B', $binary,
        '-G', 'Visual Studio 17 2022',
        '-A', 'x64'
    )

    Invoke-Checked $CMake @(
        '--build', $binary,
        '--config', 'Release'
    )

    $mh = @(Get-ChildItem $binary -Recurse -Filter minhook.lib |
        Where-Object FullName -Match '\\Release\\')

    if ($mh.Count -ne 1) {
        throw 'MinHook library not found or ambiguous.'
    }

    $oldFlags = $env:RUSTFLAGS

    try {
        $env:RUSTFLAGS = '-C target-feature=+crt-static'

        Invoke-Checked cargo @(
            'rustc',
            '--locked',
            '--release',
            '--target', 'x86_64-pc-windows-msvc',
            '--target-dir', "$root\target",
            '--',
            '-L', "native=$($mh[0].DirectoryName)"
        )
    }
    finally {
        $env:RUSTFLAGS = $oldFlags
    }

    $dll = Join-Path $root `
        'target\x86_64-pc-windows-msvc\release\better_money_transfer.dll'

    Copy-Item $dll "$dist\BetterMoneyTransfer.dll" -Force

    Write-Host 'Build completed successfully.' -ForegroundColor Green
    Get-FileHash "$dist\BetterMoneyTransfer.dll"
}
finally {
    Pop-Location
}