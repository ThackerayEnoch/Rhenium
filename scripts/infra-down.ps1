[CmdletBinding()]
param(
    [switch]$Purge,
    [switch]$Yes,
    [switch]$InfraOnly,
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
Rhenium 开发级 Docker 全栈停止与卸载脚本（Windows 11 / PowerShell）

用法：
  .\scripts\infra-down.ps1 [-Purge | --purge] [-Yes | --yes] [-InfraOnly | --infra-only] [--help]

选项：
  (默认)         安全停止并移除全部开发容器与网络（保留数据库/缓存/队列/共享数据卷）
  --infra-only   仅针对 deploy\compose.infra.yml（4 个基础设施容器）执行停用或清理
  --purge        彻底卸载：删除容器、网络并清空全部开发持久化数据卷
  -y, --yes      配合 --purge 跳过二次确认（自动化清理时使用）
  -h, --help     显示本帮助信息并退出

环境变量与退出码：
  NO_COLOR=1     关闭终端 ANSI 颜色（重定向输出时自动关闭）
  退出码         0 = 执行完成（含用户主动取消） | 1 = 执行失败 | 2 = 参数错误
"@ | Write-Host
}

$purgeFlag = [bool]$Purge
$yesFlag = [bool]$Yes
$infraOnlyFlag = [bool]$InfraOnly
foreach ($arg in $ExtraArgs) {
    switch ($arg) {
        '--purge'      { $purgeFlag = $true }
        '--infra-only' { $infraOnlyFlag = $true }
        '-y'           { $yesFlag = $true }
        '--yes'        { $yesFlag = $true }
        '-h'           { Show-Usage; exit 0 }
        '--help'       { Show-Usage; exit 0 }
        '-Help'        { Show-Usage; exit 0 }
        '/?'           { Show-Usage; exit 0 }
        default {
            [Console]::Error.WriteLine("未知参数：$arg。使用 --help 查看用法。")
            exit 2
        }
    }
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = (Resolve-Path (Join-Path $ScriptDir '..')).Path
$ComposeFileName = if ($infraOnlyFlag) { 'compose.infra.yml' } else { 'compose.dev.yml' }
$ComposeFile = Join-Path (Join-Path $RootDir 'deploy') $ComposeFileName
$EnvFile = Join-Path $RootDir '.env'

$UseColor = (-not [Console]::IsOutputRedirected) -and ([string]::IsNullOrEmpty($env:NO_COLOR))
$Esc = [char]27
$BOLD   = if ($UseColor) { "$Esc[1m" }  else { '' }
$DIM    = if ($UseColor) { "$Esc[2m" }  else { '' }
$GREEN  = if ($UseColor) { "$Esc[32m" } else { '' }
$RED    = if ($UseColor) { "$Esc[31m" } else { '' }
$YELLOW = if ($UseColor) { "$Esc[33m" } else { '' }
$CYAN   = if ($UseColor) { "$Esc[36m" } else { '' }
$RESET  = if ($UseColor) { "$Esc[0m" }  else { '' }

$TotalSteps = 2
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
        Write-Host ("`n  {0}✓ PASS{1}  {2} ({3})" -f $GREEN, $RESET, $Name, (Format-Duration $elapsed))
    }
    else {
        Add-StepResult $Name 'FAIL' $code $elapsed
        Write-Host ("`n  {0}✗ FAIL{1}  {2} (退出码 {3}, {4})" -f $RED, $RESET, $Name, $code, (Format-Duration $elapsed))
    }
    return ($code -eq 0)
}

$stackLabel = if ($infraOnlyFlag) { '开发基础设施（--infra-only）' } else { '开发全栈' }
$modeText = if ($purgeFlag) { '彻底卸载（含删卷）' } else { '安全停用（保留数据卷）' }
Write-Host ("{0}{1}Rhenium Docker {2}{3}（Windows 11）{4}" -f $BOLD, $CYAN, $stackLabel, $modeText, $RESET)
Write-Host ("  {0}编排文件:{1} {2}" -f $DIM, $RESET, $ComposeFile)
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)

if ($purgeFlag -and (-not $yesFlag)) {
    $volsWarn = if ($infraOnlyFlag) {
        'rhenium_pg_data / rhenium_redis_data / rhenium_rabbitmq_data'
    } else {
        'rhenium_pg_data / rhenium_redis_data / rhenium_rabbitmq_data / rhenium_frontend_node_modules（宿主机 HOST_DATA_DIR 不受影响）'
    }
    Write-Host ("{0}⚠ 危险操作：--purge 将永久删除 {1} 数据卷！{2}" -f $YELLOW, $volsWarn, $RESET)
    $ans = Read-Host '确认继续彻底卸载吗？[y/N]'
    if ($ans -notin @('y', 'Y', 'yes', 'YES')) {
        Write-Host '已取消彻底卸载，未改动容器或数据卷。'
        exit 0
    }
}

$TotalSw = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location $RootDir
try {
    $dockerOk = Invoke-Step '检查 Docker 环境' '确认 docker 与 Compose v2 可用。' {
        if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
            throw '未找到 docker 命令。'
        }
        & docker compose version | Out-Null
        if ($LASTEXITCODE -ne 0) { return }
        & docker info | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Host '  提示：Docker Desktop 尚未运行。'
            return
        }
        Write-Host '  ✓ Docker 与 Compose v2 就绪'
    }

    if ($dockerOk) {
        $stepTitle = if ($purgeFlag) { '卸载容器、网络并清空数据卷' } else { '停止容器并移除网络（保留数据卷）' }
        $stepDesc = if ($purgeFlag) { '执行 docker compose down -v --remove-orphans。' } else { '执行 docker compose down --remove-orphans。' }
        $null = Invoke-Step $stepTitle $stepDesc {
            $composeArgs = @()
            if (Test-Path $EnvFile) {
                $composeArgs += @('--env-file', $EnvFile)
            }
            $composeArgs += @('-f', $ComposeFile, 'down')
            if ($purgeFlag) {
                $composeArgs += '-v'
            }
            $composeArgs += '--remove-orphans'
            & docker compose @composeArgs
        }
    }
    else {
        Add-StepResult '停止/卸载开发容器' 'SKIP' 0 0
    }
}
finally {
    Pop-Location
}
$TotalSw.Stop()

$passed = 0; $failed = 0; $skipped = 0
Write-Host ""
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("{0}{1}开发基础设施清理汇总{2}" -f $BOLD, $CYAN, $RESET)
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("  {0}步骤   状态  耗时  退出码   任务项{1}" -f $DIM, $RESET)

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

if ($failed -ne 0) {
    [Console]::Error.WriteLine('  ✗ 操作未完整成功，请查看上方输出。')
    exit 1
}

if ($purgeFlag) {
    Write-Host ("  {0}✓ 开发基础设施容器与数据卷已彻底卸载。{1}" -f $GREEN, $RESET)
}
else {
    Write-Host ("  {0}✓ 开发基础设施已停用（数据库与缓存卷已保留，下次启动秒恢复）。{1}" -f $GREEN, $RESET)
}
exit 0
