# 在启动依赖构建前为当前 PowerShell 会话准备 Cargo 的 C/C++ 编译器。
param(
    [string] $EnvironmentFile,
    [switch] $Verify
)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    # panta-tests 的引导阶段没有会调用 C/C++ 编译器的依赖。
    $output = @(& cargo run --quiet --locked --package panta-tests -- toolchain --print-windows-clang-cl)
    if ($LASTEXITCODE -ne 0) {
        throw "无法为 Cargo 准备 Windows clang-cl（退出码 $LASTEXITCODE）。"
    }

    $compiler = $output | Select-Object -Last 1
    if (-not $compiler -or -not [IO.File]::Exists($compiler)) {
        throw '托管工具链未返回有效的 clang-cl 路径。'
    }

    # 带实际 target 的变量优先于 cc-rs 的其他编译器设置，完整路径能保留空格。
    $names = @('CC_x86_64-pc-windows-msvc', 'CXX_x86_64-pc-windows-msvc')
    foreach ($name in $names) {
        [Environment]::SetEnvironmentVariable($name, $compiler, 'Process')
    }
    if ($EnvironmentFile) {
        $names | ForEach-Object { "$_=$compiler" } | Add-Content -LiteralPath $EnvironmentFile -Encoding utf8
    }
    if ($Verify) {
        # CI 对干净 Cargo 构建树启用 cc-rs 日志，验证实际编译命令而非只检查变量。
        $previousDebug = $env:CC_ENABLE_DEBUG_OUTPUT
        $env:CC_ENABLE_DEBUG_OUTPUT = '1'
        try {
            New-Item -ItemType Directory -Path target -Force | Out-Null
            $log = 'target/windows-cargo-compilers.log'
            & cargo check --locked -p panta-ffi -vv *> $log
            if ($LASTEXITCODE -ne 0) {
                Get-Content -LiteralPath $log -Tail 100
                throw "Cargo 依赖编译验证失败（退出码 $LASTEXITCODE）。"
            }
            $clang = '"' + $compiler.Replace('\', '\\') + '"'
            $sources = [ordered] @{
                'link-cplusplus' = '"-c".*dummy\.cc"'
                'zstd-sys' = '"-c".*zstd[/\\]+lib[/\\]+[^"]+\.c"'
            }
            foreach ($crate in $sources.Keys) {
                $source = $sources[$crate]
                $commands = @(Select-String -LiteralPath $log -SimpleMatch -Pattern "[$crate " |
                    Where-Object { $_.Line -match "running:.*$source" })
                $otherCompiler = $commands | Where-Object { -not $_.Line.Contains($clang) }
                if ($commands.Count -eq 0 -or $otherCompiler) {
                    throw "$crate 的编译命令未全部使用托管 clang-cl ($log)。"
                }
                Write-Host "$crate 的 $($commands.Count) 条编译命令使用 $compiler"
            }
        } finally {
            $env:CC_ENABLE_DEBUG_OUTPUT = $previousDebug
        }
    }
} finally {
    Pop-Location
}
