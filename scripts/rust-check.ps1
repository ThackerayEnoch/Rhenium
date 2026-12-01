[CmdletBinding()]
param(
    [switch]$Check,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$ExtraArgs
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Continue'
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[Console]::OutputEncoding = $utf8NoBom
$OutputEncoding = $utf8NoBom

function Show-Usage {
    @"
Rhenium Rust 后端质量与依赖审计脚本（Windows 11 / PowerShell）

用法：
  .\scripts\rust-check.ps1 [-Check | --check | --help]

模式选项：
  (默认)       先按 backend\rustfmt.toml 原地格式化源码并复查，再执行其余 7 项检测
  --check      全流程只读：仅检查格式是否达标（不改写源码），并执行其余 7 项检测
  -h, --help   显示本帮助信息并退出

检测清单（共 8 项，单项失败不中断后续检查）：
  1. Rust 代码格式        cargo fmt (写入+复查 / --check 只读)
  2. Clippy 静态分析      --workspace --all-targets --all-features --locked -- -D warnings
  3. Workspace 编译检查   cargo check --workspace --all-targets --locked
  4. 单元测试 (Nextest)   cargo nextest run --profile ci --workspace --locked
  5. 刷新安全公告库       cargo deny fetch db (需联网，离线环境可能失败)
  6. 依赖策略检查         cargo deny check advisories bans sources (不含 licenses)
  7. RustSec 漏洞扫描     cargo audit --file backend\Cargo.lock
  8. 冗余依赖扫描         cargo machete backend (仅作人工复核线索，不自动删除)

环境变量与退出码：
  NO_COLOR=1   关闭终端 ANSI 颜色（重定向输出时自动关闭）
  退出码       0 = 全部通过 | 1 = 至少一项失败 | 2 = 参数或环境路径错误
"@ | Write-Host
}

$formatMode = if ($Check) { 'check' } else { 'write' }
foreach ($arg in $ExtraArgs) {
    switch ($arg) {
        '--check' { $formatMode = 'check' }
        '-h'      { Show-Usage; exit 0 }
        '--help'  { Show-Usage; exit 0 }
        '-Help'   { Show-Usage; exit 0 }
        '/?'      { Show-Usage; exit 0 }
        default {
            [Console]::Error.WriteLine("未知参数：$arg。使用 --help 查看用法。")
            exit 2
        }
    }
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = (Resolve-Path (Join-Path $ScriptDir '..')).Path
$BackendDir = Join-Path $RootDir 'backend'
$Manifest = Join-Path $BackendDir 'Cargo.toml'

foreach ($candBin in @(
    (Join-Path $env:USERPROFILE '.cargo\bin'),
    (Join-Path $env:LOCALAPPDATA 'pnpm'),
    (Join-Path $env:APPDATA 'npm')
)) {
    if ($candBin -and (Test-Path $candBin) -and ($env:Path -split ';' -notcontains $candBin)) {
        $env:Path = "$candBin;$env:Path"
    }
}

if (-not (Test-Path $Manifest)) {
    [Console]::Error.WriteLine("未找到 Rust Workspace 清单：$Manifest")
    exit 2
}

$UseColor = (-not [Console]::IsOutputRedirected) -and ([string]::IsNullOrEmpty($env:NO_COLOR))
$Esc = [char]27
$BOLD   = if ($UseColor) { "$Esc[1m" }  else { '' }
$DIM    = if ($UseColor) { "$Esc[2m" }  else { '' }
$GREEN  = if ($UseColor) { "$Esc[32m" } else { '' }
$RED    = if ($UseColor) { "$Esc[31m" } else { '' }
$YELLOW = if ($UseColor) { "$Esc[33m" } else { '' }
$CYAN   = if ($UseColor) { "$Esc[36m" } else { '' }
$RESET  = if ($UseColor) { "$Esc[0m" }  else { '' }

$TotalSteps = 8
$Rule = ('─' * 72)
$Steps = New-Object System.Collections.Generic.List[object]

function Format-Duration([double]$Seconds) {
    $s = [int][Math]::Floor($Seconds)
    if ($s -ge 60) {
        return ('{0}m{1:00}s' -f [int][Math]::Floor($s / 60), ($s % 60))
    }
    return ('{0}s' -f $s)
}

function Invoke-CheckStep([string]$Name, [string]$Description, [string]$CmdPreview, [scriptblock]$Action) {
    $idx = $Steps.Count + 1
    Write-Host ""
    Write-Host ("{0}{1}[{2}/{3}] {4}{5}" -f $BOLD, $CYAN, $idx, $TotalSteps, $Name, $RESET)
    Write-Host ("  {0}说明：{1}{2}" -f $DIM, $RESET, $Description)
    Write-Host ("  {0}命令：{1}{2}`n" -f $DIM, $CmdPreview, $RESET)

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $code = 0
    try {
        $global:LASTEXITCODE = 0
        & $Action
        if ($LASTEXITCODE -ne 0) {
            $code = $LASTEXITCODE
        }
    }
    catch {
        [Console]::Error.WriteLine($_.Exception.Message)
        $code = if ($LASTEXITCODE -ne 0) { $LASTEXITCODE } else { 1 }
    }
    $sw.Stop()
    $elapsed = $sw.Elapsed.TotalSeconds

    $Steps.Add([pscustomobject]@{
        Name     = $Name
        Code     = $code
        Duration = $elapsed
    })

    Write-Host ""
    $durStr = Format-Duration $elapsed
    if ($code -eq 0) {
        Write-Host ("  {0}✓ PASS{1}  {2} {3}({4}){5}" -f $GREEN, $RESET, $Name, $DIM, $durStr, $RESET)
    }
    else {
        Write-Host ("  {0}✗ FAIL{1}  {2} {3}(退出码 {4}, {5}){6}" -f $RED, $RESET, $Name, $DIM, $code, $durStr, $RESET)
    }
}

$TotalSw = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location $RootDir
try {
    Write-Host ("{0}{1}Rhenium Rust 后端质量检测（共 {2} 项 · Windows 11）{3}" -f $BOLD, $CYAN, $TotalSteps, $RESET)
    Write-Host ("  {0}Workspace:{1} {2}" -f $DIM, $RESET, $Manifest)
    if ($formatMode -eq 'write') {
        Write-Host ("  {0}模式:{1}      {2}自动格式化 + 全量校验（会原地更新 .rs 格式，只读请加 --check）{3}" -f $DIM, $RESET, $YELLOW, $RESET)
    }
    else {
        Write-Host ("  {0}模式:{1}      {2}只读校验（--check，不改写任何源码）{3}" -f $DIM, $RESET, $CYAN, $RESET)
    }
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)

    if ($formatMode -eq 'write') {
        Invoke-CheckStep `
            'Rust 代码格式化' `
            '按 backend\rustfmt.toml 原地格式化源码，随后复查工作区是否全部达标。' `
            'cargo fmt --manifest-path backend/Cargo.toml --all ; cargo fmt ... --check' {
            & cargo fmt --manifest-path $Manifest --all
            if ($LASTEXITCODE -ne 0) { return }
            & cargo fmt --manifest-path $Manifest --all -- --check
        }
    }
    else {
        Invoke-CheckStep `
            'Rust 格式只读检查' `
            '对照 backend\rustfmt.toml 检查工作区格式差异，不会修改任何源码文件。' `
            'cargo fmt --manifest-path backend/Cargo.toml --all -- --check' {
            & cargo fmt --manifest-path $Manifest --all -- --check
        }
    }

    Invoke-CheckStep `
        'Clippy 静态分析' `
        '对全部 Target 与 Feature 启用严格静态检查，任何编译/Clippy 警告均视为失败。' `
        'cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings' {
        & cargo clippy --manifest-path $Manifest --workspace --all-targets --all-features --locked -- -D warnings
    }

    Invoke-CheckStep `
        'Workspace 编译检查' `
        '严格按 backend\Cargo.lock 校验所有 Crate、Bin、Test 与 Example 的类型和编译兼容性。' `
        'cargo check --manifest-path backend/Cargo.toml --workspace --all-targets --locked' {
        & cargo check --manifest-path $Manifest --workspace --all-targets --locked
    }

    Invoke-CheckStep `
        '单元测试 (Nextest CI)' `
        '加载 backend\.config\nextest.toml 的 ci 配置运行全部后端测试（禁止自动重试）。' `
        'cargo nextest run --manifest-path backend/Cargo.toml --profile ci --workspace --locked' {
        & cargo nextest run --manifest-path $Manifest --profile ci --workspace --locked
    }

    Invoke-CheckStep `
        '刷新安全公告库 (cargo-deny)' `
        '拉取/更新本机 RustSec 公告数据库缓存（需要联网，离线环境预计失败）。' `
        'cargo deny --manifest-path backend/Cargo.toml fetch db' {
        & cargo deny --manifest-path $Manifest fetch db
    }

    Invoke-CheckStep `
        '依赖策略检查 (cargo-deny)' `
        '依据 backend\deny.toml 校验漏洞公告、禁用项与依赖来源（按当前基线跳过 licenses）。' `
        'cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph advisories bans sources' {
        & cargo deny --manifest-path $Manifest --locked check --hide-inclusion-graph advisories bans sources
    }

    $LockFile = Join-Path $BackendDir 'Cargo.lock'
    Invoke-CheckStep `
        'RustSec 漏洞扫描 (cargo-audit)' `
        '对照 RustSec 公告库扫描 backend\Cargo.lock 中是否存在已知 CVE 安全漏洞。' `
        'cargo audit --file backend/Cargo.lock' {
        & cargo audit --file $LockFile
    }

    Invoke-CheckStep `
        '疑似冗余依赖扫描 (cargo-machete)' `
        '识别 Cargo.toml 中暂未在源码引用的依赖；阶段性预留依赖须人工复核，勿盲目删除。' `
        'cargo machete backend' {
        & cargo machete $BackendDir
    }
}
finally {
    Pop-Location
}
$TotalSw.Stop()

$passed = 0; $failed = 0
Write-Host ""
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("{0}{1}检测结果汇总{2}" -f $BOLD, $CYAN, $RESET)
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("  {0}步骤   状态  耗时  退出码   检测项目{1}" -f $DIM, $RESET)

for ($i = 0; $i -lt $Steps.Count; $i++) {
    $idx = $i + 1
    $s = $Steps[$i]
    $durStr = Format-Duration $s.Duration
    if ($s.Code -eq 0) {
        $passed++
        Write-Host ("  [{0}/{1}]  {2}PASS{3}  {4,-4}  {5,-7}  |  {6}" -f $idx, $TotalSteps, $GREEN, $RESET, $durStr, '-', $s.Name)
    }
    else {
        $failed++
        Write-Host ("  [{0}/{1}]  {2}FAIL{3}  {4,-4}  {5,-7}  |  {6}" -f $idx, $TotalSteps, $RED, $RESET, $durStr, ("exit {0}" -f $s.Code), $s.Name)
    }
}

Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("  总计 {0} 项：{1}{2} 通过{3}，{4}{5} 失败{6}，总耗时 {7}" -f $Steps.Count, $GREEN, $passed, $RESET, $RED, $failed, $RESET, (Format-Duration $TotalSw.Elapsed.TotalSeconds))

if ($failed -ne 0) {
    [Console]::Error.WriteLine(("  ✗ 结论：存在未通过项，请对照上方对应 [序号/{0}] 的工具输出排查。" -f $TotalSteps))
    exit 1
}

Write-Host ("  {0}✓ 结论：全部 {1} 项 Rust 检查通过。{2}" -f $GREEN, $TotalSteps, $RESET)
exit 0
