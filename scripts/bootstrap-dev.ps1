[CmdletBinding()]
param(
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
Rhenium 本地开发环境初始化脚本（Windows 11 / PowerShell）

用法：
  .\scripts\bootstrap-dev.ps1 [--help]

执行步骤：
  [1/3] 检查本机必需工具链（cargo、rustc、pnpm）
  [2/3] 初始化环境变量文件（若缺少 .env 则从 .env.example 复制）
  [3/3] 安装前端依赖（cd frontend; pnpm install）

环境变量与退出码：
  NO_COLOR=1   关闭终端 ANSI 颜色（重定向输出时自动关闭）
  退出码       0 = 初始化完成 | 1 = 工具检查或安装失败 | 2 = 参数错误
"@ | Write-Host
}

if ($ExtraArgs) {
    if ($ExtraArgs.Count -eq 1 -and ($ExtraArgs[0] -eq '-h' -or $ExtraArgs[0] -eq '--help' -or $ExtraArgs[0] -eq '-Help' -or $ExtraArgs[0] -eq '/?')) {
        Show-Usage
        exit 0
    }
    [Console]::Error.WriteLine("参数错误：$($ExtraArgs -join ' ')。使用 --help 查看用法。")
    exit 2
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = (Resolve-Path (Join-Path $ScriptDir '..')).Path

$UseColor = (-not [Console]::IsOutputRedirected) -and ([string]::IsNullOrEmpty($env:NO_COLOR))
$Esc = [char]27
$BOLD   = if ($UseColor) { "$Esc[1m" }  else { '' }
$DIM    = if ($UseColor) { "$Esc[2m" }  else { '' }
$GREEN  = if ($UseColor) { "$Esc[32m" } else { '' }
$RED    = if ($UseColor) { "$Esc[31m" } else { '' }
$YELLOW = if ($UseColor) { "$Esc[33m" } else { '' }
$CYAN   = if ($UseColor) { "$Esc[36m" } else { '' }
$RESET  = if ($UseColor) { "$Esc[0m" }  else { '' }

$TotalSteps = 3
$Rule = ('─' * 72)
$Steps = New-Object System.Collections.Generic.List[object]

function Format-Duration([double]$Seconds) {
    $s = [int][Math]::Floor($Seconds)
    if ($s -ge 60) {
        return ('{0}m{1:00}s' -f [int][Math]::Floor($s / 60), ($s % 60))
    }
    return ('{0}s' -f $s)
}

function Add-StepResult([string]$Name, [string]$State, [int]$Code, [double]$Seconds) {
    $Steps.Add([pscustomobject]@{
        Name     = $Name
        State    = $State
        Code     = $Code
        Duration = $Seconds
    })
}

function Invoke-Step([string]$Name, [string]$Description, [scriptblock]$Action) {
    $idx = $Steps.Count + 1
    Write-Host ""
    Write-Host ("{0}{1}[{2}/{3}] {4}{5}" -f $BOLD, $CYAN, $idx, $TotalSteps, $Name, $RESET)
    Write-Host ("  {0}说明：{1}{2}`n" -f $DIM, $RESET, $Description)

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

    if ($code -eq 0) {
        Add-StepResult $Name 'PASS' 0 $elapsed
        Write-Host ("  {0}✓ PASS{1}  {2} ({3})" -f $GREEN, $RESET, $Name, (Format-Duration $elapsed))
    }
    else {
        Add-StepResult $Name 'FAIL' $code $elapsed
        Write-Host ("  {0}✗ FAIL{1}  {2} (退出码 {3}, {4})" -f $RED, $RESET, $Name, $code, (Format-Duration $elapsed))
    }
    return ($code -eq 0)
}

$TotalSw = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location $RootDir
try {
    Write-Host ("{0}{1}Rhenium 本地开发环境初始化（Windows 11）{2}" -f $BOLD, $CYAN, $RESET)
    Write-Host ("  {0}仓库根目录:{1} {2}" -f $DIM, $RESET, $RootDir)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)

    $toolsOk = Invoke-Step '检查必需工具链 (cargo / rustc / pnpm)' '确认基础构建命令均已安装并位于 PATH。' {
        foreach ($bin in @('cargo', 'rustc', 'pnpm')) {
            $cmd = Get-Command $bin -ErrorAction SilentlyContinue
            if (-not $cmd) {
                throw "缺少必需工具：$bin"
            }
            Write-Host ("  {0}✓ 已就绪{1}  {2} ({3})" -f $GREEN, $RESET, $bin, $cmd.Source)
        }
    }

    $null = Invoke-Step '检查本地 .env 环境配置' '若缺少 .env 则从 .env.example 复制，已有文件不会被覆盖。' {
        if (-not (Test-Path '.env')) {
            Copy-Item '.env.example' '.env'
            Write-Host ("  {0}✓ 已创建{1}  .env（来源：.env.example）" -f $GREEN, $RESET)
        }
        else {
            Write-Host ("  {0}ℹ 已跳过{1}  检测到现有 .env，保留当前本地配置" -f $YELLOW, $RESET)
        }
    }

    if ($toolsOk) {
        $null = Invoke-Step '安装前端依赖 (frontend)' '在 frontend\ 下执行 pnpm install。' {
            Push-Location (Join-Path $RootDir 'frontend')
            try {
                $global:LASTEXITCODE = 0
                & pnpm install
                if ($LASTEXITCODE -ne 0) {
                    throw "pnpm install 失败（退出码 $LASTEXITCODE）"
                }
            }
            finally {
                Pop-Location
            }
        }
    }
    else {
        Add-StepResult '安装前端依赖 (frontend)' 'SKIP' 0 0
    }
}
finally {
    Pop-Location
}
$TotalSw.Stop()

$passed = 0; $failed = 0; $skipped = 0
Write-Host ""
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("{0}{1}开发环境初始化汇总{2}" -f $BOLD, $CYAN, $RESET)
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("  {0}步骤   状态  耗时  退出码   初始化任务{1}" -f $DIM, $RESET)

for ($i = 0; $i -lt $Steps.Count; $i++) {
    $idx = $i + 1
    $s = $Steps[$i]
    $durStr = Format-Duration $s.Duration
    switch ($s.State) {
        'PASS' {
            $passed++
            Write-Host ("  [{0}/{1}]  {2}PASS{3}  {4,-4}  {5,-7}  |  {6}" -f $idx, $TotalSteps, $GREEN, $RESET, $durStr, '-', $s.Name)
        }
        'FAIL' {
            $failed++
            Write-Host ("  [{0}/{1}]  {2}FAIL{3}  {4,-4}  {5,-7}  |  {6}" -f $idx, $TotalSteps, $RED, $RESET, $durStr, ("exit {0}" -f $s.Code), $s.Name)
        }
        'SKIP' {
            $skipped++
            Write-Host ("  [{0}/{1}]  {2}SKIP{3}  {4,-4}  {5,-7}  |  {6}" -f $idx, $TotalSteps, $YELLOW, $RESET, $durStr, '-', $s.Name)
        }
    }
}

Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("  总计 {0} 项：{1}{2} 通过{3}，{4}{5} 失败{6}，{7}{8} 跳过{9}，总耗时 {10}" -f $TotalSteps, $GREEN, $passed, $RESET, $RED, $failed, $RESET, $YELLOW, $skipped, $RESET, (Format-Duration $TotalSw.Elapsed.TotalSeconds))

if ($failed -ne 0 -or $skipped -ne 0) {
    [Console]::Error.WriteLine("  ✗ 初始化未完整通过，请按上方提示补齐环境后重试。")
    exit 1
}

Write-Host ("  {0}✓ 初始化完成，常用下一步：{1}" -f $GREEN, $RESET)
Write-Host ("    {0}1){1} 启动开发底座:   {2}docker compose -f deploy/compose.infra.yml up -d{3}" -f $CYAN, $RESET, $BOLD, $RESET)
Write-Host ("    {0}2){1} 校验 API 契约:  {2}.\scripts\verify-contracts.ps1{3} / {2}.\scripts\sync-contracts.ps1{3}" -f $CYAN, $RESET, $BOLD, $RESET)
Write-Host ("    {0}3){1} 打开工具箱:     {2}.\scripts\rhenium.cmd{3} (或 {2}.\scripts\rhenium.ps1{3})" -f $CYAN, $RESET, $BOLD, $RESET)
exit 0
