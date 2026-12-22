[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Command = 'menu',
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
Rhenium 开发检查与常用工具箱（Windows 11 / PowerShell）

用法：
  .\scripts\rhenium.ps1 [命令]
  .\scripts\rhenium.cmd [命令]

不带参数直接运行：
  按「高频日常 -> 中频专项 -> 低频运维」打开交互菜单，输入 0 看通俗讲解，输入 q 退出。

可用快捷子命令：
  guide               打印全脚本大白话讲解（讲述各项用途与检查内容）
  update              一键更新全部业务（契约 -> 重编 API/Judger -> 重启前端/Nginx）
  update-api          重编译并重启 rhenium-api 容器
  update-judger       重编译并重启 rhenium-judger 容器
  contracts-sync      API 契约生成并校验（写入生成契约 -> git 预览 -> 只读复核）
  restart-frontend    重启 frontend 前端开发容器
  reinstall-frontend  重新安装前端依赖并重建启动 frontend 容器
  restart-nginx       重启 Nginx 反向代理容器
  logs-api            查看 rhenium-api 容器日志
  logs-judger         查看 rhenium-judger 容器日志
  logs-frontend       查看 frontend 容器日志
  logs                同屏查看 api + judger + frontend 聚合日志
  flow                全栈全面检查流（OpenSpec + Rust 8 项体检 + 契约 + 前端全套）
  check               日常离线快检（Clippy + cargo test + 契约校验 + 前端 check/test）
  contracts           API 契约只读校验（verify-contracts.ps1，不修改工作区）
  fmt                 Rust 原地格式化并复查格式
  openspec            OpenSpec 严格合规校验（validate --all --strict + --archived）
  build               全栈构建检查（后端 Release + 契约校验 + 前端 check/build）
  infra-only-up       仅启动 4 个基础设施容器（Postgres/Redis/RabbitMQ/go-judge，不建库）
  infra-only-down     仅停用 4 个基础设施容器（保留数据卷）
  stack-up            启动整个业务（8 容器全栈，不重复建库灌数）
  stack-down          停用整个业务（安全停用全栈容器，保留数据卷）
  infra-up            一键构建并启动开发全栈（8 容器）+ 建库灌数（infra-up.ps1）
  infra-down          安全停用开发全栈容器（保留数据卷，infra-down.ps1）
  infra-purge         彻底卸载开发全栈容器与全部持久卷（infra-down.ps1 --purge）
  db-init             在运行中的 Postgres 容器内幂等建表并注入种子数据
  menu                进入交互式菜单
  -h, --help          显示本帮助信息并退出

环境变量与退出码：
  NO_COLOR=1      关闭终端 ANSI 颜色（重定向输出时自动关闭）
  退出码          0 = 执行成功 | 1 = 存在失败项 | 2 = 参数或环境错误
"@ | Write-Host
}

if ($ExtraArgs -and $ExtraArgs.Count -gt 0) {
    [Console]::Error.WriteLine("参数过多：$($ExtraArgs -join ' ')。使用 --help 查看用法。")
    exit 2
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = (Resolve-Path (Join-Path $ScriptDir '..')).Path
. (Join-Path (Join-Path $ScriptDir 'lib') 'db-migrate.ps1')
$BackendDir = Join-Path $RootDir 'backend'
$Manifest = Join-Path $BackendDir 'Cargo.toml'
$FrontendDir = Join-Path $RootDir 'frontend'

foreach ($candBin in @(
    (Join-Path $env:USERPROFILE '.cargo\bin'),
    (Join-Path $env:LOCALAPPDATA 'pnpm'),
    (Join-Path $env:APPDATA 'npm')
)) {
    if ($candBin -and (Test-Path $candBin) -and ($env:Path -split ';' -notcontains $candBin)) {
        $env:Path = "$candBin;$env:Path"
    }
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

$Rule = ('─' * 72)

function Format-Duration([double]$Seconds) {
    $s = [int][Math]::Floor($Seconds)
    if ($s -ge 60) {
        return ('{0}m{1:00}s' -f [int][Math]::Floor($s / 60), ($s % 60))
    }
    return ('{0}s' -f $s)
}

function Invoke-OpenSpec([string[]]$ToolArgs) {
    $rootBinDir = Join-Path (Join-Path $RootDir 'node_modules') '.bin'
    foreach ($candidate in @('openspec.cmd', 'openspec')) {
        $p = Join-Path $rootBinDir $candidate
        if (Test-Path $p) {
            & $p @ToolArgs
            return
        }
    }
    if (Get-Command pnpm -ErrorAction SilentlyContinue) {
        & pnpm exec openspec @ToolArgs
        return
    }
    [Console]::Error.WriteLine('  未找到 OpenSpec CLI（需 node_modules\.bin\openspec.cmd 或 pnpm）')
    $global:LASTEXITCODE = 2
}

function Invoke-Vp([string[]]$ToolArgs) {
    $feBinDir = Join-Path (Join-Path $FrontendDir 'node_modules') '.bin'
    Push-Location $FrontendDir
    try {
        foreach ($candidate in @('vp.cmd', 'vp.exe', 'vp')) {
            $p = Join-Path $feBinDir $candidate
            if (Test-Path $p) {
                & $p @ToolArgs
                return
            }
        }
        if (Get-Command pnpm -ErrorAction SilentlyContinue) {
            & pnpm exec vp @ToolArgs
            return
        }
        [Console]::Error.WriteLine('  未找到 Vite+ CLI（需 frontend\node_modules\.bin\vp.cmd 或 pnpm）')
        $global:LASTEXITCODE = 2
    }
    finally {
        Pop-Location
    }
}

# --- 通用步骤执行与汇总引擎 ---------------------------------------------------

$script:FlowResults = New-Object System.Collections.Generic.List[object]
$script:FlowTotalSteps = 0
$script:FlowStopwatch = $null

function Reset-Flow([int]$Total, [string]$Title, [string]$Subtitle) {
    $script:FlowResults = New-Object System.Collections.Generic.List[object]
    $script:FlowTotalSteps = $Total
    $script:FlowStopwatch = [System.Diagnostics.Stopwatch]::StartNew()

    Write-Host ""
    Write-Host ("{0}{1}{2}（共 {3} 项）{4}" -f $BOLD, $CYAN, $Title, $script:FlowTotalSteps, $RESET)
    Write-Host ("  {0}仓库根目录:{1} {2}" -f $DIM, $RESET, $RootDir)
    Write-Host ("  {0}说明:{1}       {2}" -f $DIM, $RESET, $Subtitle)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
}

function Invoke-FlowStep([string]$Name, [string]$Description, [string]$CmdPreview, [scriptblock]$Action) {
    $idx = $script:FlowResults.Count + 1
    Write-Host ""
    Write-Host ("{0}{1}[{2,2}/{3}] {4}{5}" -f $BOLD, $CYAN, $idx, $script:FlowTotalSteps, $Name, $RESET)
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

    $script:FlowResults.Add([pscustomobject]@{
        Name     = $Name
        Code     = $code
        Duration = $elapsed
    })

    Write-Host ""
    if ($code -eq 0) {
        Write-Host ("  {0}✓ PASS{1}  {2} ({3})" -f $GREEN, $RESET, $Name, (Format-Duration $elapsed))
    }
    else {
        Write-Host ("  {0}✗ FAIL{1}  {2} (退出码 {3}, {4})" -f $RED, $RESET, $Name, $code, (Format-Duration $elapsed))
    }
}

function Show-FlowSummary([string]$SummaryTitle) {
    $script:FlowStopwatch.Stop()
    $totalElapsed = $script:FlowStopwatch.Elapsed.TotalSeconds
    $passed = 0; $failed = 0

    Write-Host ""
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
    Write-Host ("{0}{1}{2}{3}" -f $BOLD, $CYAN, $SummaryTitle, $RESET)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
    Write-Host ("  {0}步骤     状态  耗时  退出码   检查/任务项{1}" -f $DIM, $RESET)

    for ($i = 0; $i -lt $script:FlowResults.Count; $i++) {
        $idx = $i + 1
        $r = $script:FlowResults[$i]
        $durStr = Format-Duration $r.Duration
        if ($r.Code -eq 0) {
            $passed++
            Write-Host ("  [{0,2}/{1}]  {2}PASS{3}  {4,-4}  {5,-7}  |  {6}" -f $idx, $script:FlowTotalSteps, $GREEN, $RESET, $durStr, '-', $r.Name)
        }
        else {
            $failed++
            Write-Host ("  [{0,2}/{1}]  {2}FAIL{3}  {4,-4}  {5,-7}  |  {6}" -f $idx, $script:FlowTotalSteps, $RED, $RESET, $durStr, ("exit {0}" -f $r.Code), $r.Name)
        }
    }

    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
    Write-Host ("  总计 {0} 项：{1}{2} 通过{3}，{4}{5} 失败{6}，总耗时 {7}" -f $script:FlowResults.Count, $GREEN, $passed, $RESET, $RED, $failed, $RESET, (Format-Duration $totalElapsed))

    if ($failed -ne 0) {
        Write-Host ("  {0}✗ 存在未通过项，请查看上方对应 [序号/{1}] 的工具输出排查。{2}" -f $RED, $script:FlowTotalSteps, $RESET)
        return 1
    }
    Write-Host ("  {0}✓ 全部 {1} 项完成且通过。{2}" -f $GREEN, $script:FlowTotalSteps, $RESET)
    return 0
}

# --- 1) 全栈全面检查流（14 步只读）------------------------------------------

function Invoke-ComprehensiveCheckFlow {
    Reset-Flow 14 'Rhenium 全栈全面检查流（只读不改源码 · Windows 11）' `
        '覆盖 OpenSpec、Rust 全量 8 项体检、API 契约与前端全套验证；单项失败不中断，最终统一汇总。'

    Invoke-FlowStep 'OpenSpec 活动项严格校验' '校验所有活动 Specs 与 Changes 的格式和规则。' 'openspec validate --all --strict' {
        Invoke-OpenSpec @('validate', '--all', '--strict')
    }
    Invoke-FlowStep 'OpenSpec 归档任务校验' '确认已归档 Changes 的任务清单全部完成。' 'openspec validate --archived' {
        Invoke-OpenSpec @('validate', '--archived')
    }
    Invoke-FlowStep 'Rust 格式只读检查' '对照 backend\rustfmt.toml 检查工作区格式差异，不会修改源码。' 'cargo fmt --manifest-path backend/Cargo.toml --all -- --check' {
        & cargo fmt --manifest-path $Manifest --all -- --check
    }
    Invoke-FlowStep 'Clippy 静态分析' '全 Workspace、全 Target 与全 Feature 严格检查（-D warnings）。' 'cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings' {
        & cargo clippy --manifest-path $Manifest --workspace --all-targets --all-features --locked -- -D warnings
    }
    Invoke-FlowStep 'Workspace 编译检查' '严格按 backend\Cargo.lock 验证全量类型与编译兼容性。' 'cargo check --manifest-path backend/Cargo.toml --workspace --all-targets --locked' {
        & cargo check --manifest-path $Manifest --workspace --all-targets --locked
    }
    Invoke-FlowStep '单元测试 (Nextest CI)' '按 backend\.config\nextest.toml 的 ci 配置运行后端全部测试（禁重试）。' 'cargo nextest run --manifest-path backend/Cargo.toml --profile ci --workspace --locked' {
        & cargo nextest run --manifest-path $Manifest --profile ci --workspace --locked
    }
    Invoke-FlowStep '刷新安全公告库 (cargo-deny)' '刷新本机 RustSec 公告缓存（需联网，离线环境预期失败）。' 'cargo deny --manifest-path backend/Cargo.toml fetch db' {
        & cargo deny --manifest-path $Manifest fetch db
    }
    Invoke-FlowStep '依赖策略检查 (cargo-deny)' '依据 backend\deny.toml 全量校验公告、禁用项、许可证与来源。' 'cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph all' {
        & cargo deny --manifest-path $Manifest --locked check --hide-inclusion-graph all
    }
    $lockFile = Join-Path $BackendDir 'Cargo.lock'
    Invoke-FlowStep 'RustSec 漏洞扫描 (cargo-audit)' '对照 RustSec 公告库扫描 backend\Cargo.lock 中的已知 CVE 漏洞。' 'cargo audit --file backend/Cargo.lock' {
        & cargo audit --file $lockFile
    }
    Invoke-FlowStep '疑似冗余依赖扫描 (cargo-machete)' '检出 Cargo.toml 中暂未在源码引用的依赖（仅作人工复核线索）。' 'cargo machete backend' {
        & cargo machete $BackendDir
    }
    $verifyScript = Join-Path $ScriptDir 'verify-contracts.ps1'
    Invoke-FlowStep 'API 契约一致性只读校验' '导出至临时目录比对 openapi.json、contracts\ts 与 schema.d.ts（只读）。' '.\scripts\verify-contracts.ps1' {
        & $verifyScript
    }
    Invoke-FlowStep '前端综合检查 (vp check)' '运行前端格式化、Oxlint 与 TypeScript 类型检查。' '(cd frontend; vp check)' {
        Invoke-Vp @('check')
    }
    Invoke-FlowStep '前端单元测试 (vp test)' '非监听模式执行 Vitest 测试套件。' '(cd frontend; vp test --run)' {
        Invoke-Vp @('test', '--run')
    }
    Invoke-FlowStep '前端生产构建 (vp build)' '验证前端 SPA 能否完整打包输出至 dist\。' '(cd frontend; vp build)' {
        Invoke-Vp @('build')
    }

    return (Show-FlowSummary '全栈全面检查流结果汇总')
}

# --- 2) 日常离线快检（5 步汇总）---------------------------------------------

function Invoke-QuickCheckFlow {
    Reset-Flow 5 'Rhenium 日常离线快检（等价 make check）' `
        '跳过耗时打包与联网漏洞库扫描，快速校验 Clippy、Rust 测试、API 契约及前端检查/单测。'

    Invoke-FlowStep 'Rust Clippy 静态分析' '检查全 Workspace 与全部 Target（-D warnings）。' 'cargo clippy --manifest-path backend/Cargo.toml --workspace --all-targets --locked -- -D warnings' {
        & cargo clippy --manifest-path $Manifest --workspace --all-targets --locked -- -D warnings
    }
    Invoke-FlowStep 'Rust 单元测试 (cargo test)' '按 Cargo.lock 锁定依赖运行全部后端测试。' 'cargo test --manifest-path backend/Cargo.toml --workspace --locked' {
        & cargo test --manifest-path $Manifest --workspace --locked
    }
    $verifyScript = Join-Path $ScriptDir 'verify-contracts.ps1'
    Invoke-FlowStep 'API 契约只读校验' '导出至临时目录比对 openapi.json、contracts\ts 与 schema.d.ts。' '.\scripts\verify-contracts.ps1' {
        & $verifyScript
    }
    Invoke-FlowStep '前端综合检查 (vp check)' '检查前端代码格式、Lint 与 TypeScript 类型。' '(cd frontend; vp check)' {
        Invoke-Vp @('check')
    }
    Invoke-FlowStep '前端单元测试 (vp test)' '非监听模式运行 Vitest 单测。' '(cd frontend; vp test --run)' {
        Invoke-Vp @('test', '--run')
    }

    return (Show-FlowSummary '日常离线快检结果汇总')
}

# --- 3) API 契约生成与校验流程 ------------------------------------------------

function Invoke-ContractsGenerateAndVerify([bool]$RequireConfirm) {
    if ($RequireConfirm) {
        Write-Host ("{0}⚠ 将从 Rust 后端重新生成并覆盖 contracts\openapi.json、contracts\ts\ 与 frontend\src\api\generated\schema.d.ts。{1}" -f $YELLOW, $RESET)
        $ans = Read-Host '确认继续生成并校验吗？[y/N]'
        if ($ans -notin @('y', 'Y', 'yes', 'YES')) {
            Write-Host '已取消 API 契约生成。'
            return 0
        }
    }

    Reset-Flow 3 'API 契约生成与校验流程' `
        '同步生成契约文件 -> 查看工作区变更范围 -> 只读回检确认前后端一致。'

    $syncScript = Join-Path $ScriptDir 'sync-contracts.ps1'
    $verifyScript = Join-Path $ScriptDir 'verify-contracts.ps1'

    Invoke-FlowStep '生成并写入 API 契约产物' '运行 sync-contracts.ps1 更新 openapi.json、contracts\ts 与 schema.d.ts。' '.\scripts\sync-contracts.ps1' {
        & $syncScript
    }
    Invoke-FlowStep '查看契约文件变更范围' '展示 contracts\ 与 frontend\src\api\generated\ 的 git 状态和变更统计。' 'git status -s ; git diff --stat' {
        & git status -s -- contracts/ frontend/src/api/generated/
        if ($LASTEXITCODE -ne 0) { return }
        & git diff --stat -- contracts/ frontend/src/api/generated/
    }
    Invoke-FlowStep '只读复核契约一致性' '用 verify-contracts.ps1 复查生成产物是否稳定无漂移。' '.\scripts\verify-contracts.ps1' {
        & $verifyScript
    }

    return (Show-FlowSummary 'API 契约生成与校验结果汇总')
}

# --- 5/6/7/8 专项流程 ---------------------------------------------------------

function Invoke-RustFmtFix {
    Reset-Flow 2 'Rust 代码自动格式化与复查' '按 backend\rustfmt.toml 原地整理源码格式，再执行 --check 复核。'
    Invoke-FlowStep '执行 cargo fmt 原地格式化' '更新 Workspace 下所有 Rust 源文件的排版。' 'cargo fmt --manifest-path backend/Cargo.toml --all' {
        & cargo fmt --manifest-path $Manifest --all
    }
    Invoke-FlowStep '复查 Rust 代码格式' '确认整个 Workspace 已无格式差异。' 'cargo fmt --manifest-path backend/Cargo.toml --all -- --check' {
        & cargo fmt --manifest-path $Manifest --all -- --check
    }
    return (Show-FlowSummary 'Rust 自动格式化结果汇总')
}

function Invoke-OpenSpecValidateBoth {
    Reset-Flow 2 'OpenSpec 严格合规校验' '同时校验活动 Specs/Changes 与已归档 Changes 的任务完成情况（只读）。'
    Invoke-FlowStep 'OpenSpec 活动项严格校验' '严格检查所有活动 Specs 与 Changes。' 'openspec validate --all --strict' {
        Invoke-OpenSpec @('validate', '--all', '--strict')
    }
    Invoke-FlowStep 'OpenSpec 归档任务校验' '校验已归档 Changes 的任务清单是否全部勾选。' 'openspec validate --archived' {
        Invoke-OpenSpec @('validate', '--archived')
    }
    return (Show-FlowSummary 'OpenSpec 严格校验结果汇总')
}

function Invoke-OpenSpecOverview {
    Reset-Flow 3 'OpenSpec 状态总览' '检查 OpenSpec 目录健康度、当前活动变更进度与列表（只读）。'
    Invoke-FlowStep 'OpenSpec 环境诊断' '检查 OpenSpec 根目录配置与关联状态。' 'openspec doctor' {
        Invoke-OpenSpec @('doctor')
    }
    Invoke-FlowStep 'OpenSpec 变更状态' '查看当前活动 Change 产物进度。' 'openspec status' {
        Invoke-OpenSpec @('status')
    }
    Invoke-FlowStep 'OpenSpec 活动列表' '列出所有未归档 Change。' 'openspec list' {
        Invoke-OpenSpec @('list')
    }
    return (Show-FlowSummary 'OpenSpec 状态总览汇总')
}

function Invoke-BuildFlow {
    Reset-Flow 4 'Rhenium 全栈构建检查（等价 make build）' '编译后端 Release 二进制 -> 只读校验契约 -> 检查前端并打包 dist\。'
    Invoke-FlowStep '后端 Release 编译' '构建 rhenium-api 与 rhenium-judger 的 Release 产物。' 'cargo build --release --locked --manifest-path backend/Cargo.toml -p rhenium-api -p rhenium-judger' {
        & cargo build --release --locked --manifest-path $Manifest -p rhenium-api -p rhenium-judger
    }
    $verifyScript = Join-Path $ScriptDir 'verify-contracts.ps1'
    Invoke-FlowStep 'API 契约只读校验' '确认生成契约与当前后端一致。' '.\scripts\verify-contracts.ps1' {
        & $verifyScript
    }
    Invoke-FlowStep '前端综合检查 (vp check)' '打包前执行格式、Lint 与 TypeScript 检查。' '(cd frontend; vp check)' {
        Invoke-Vp @('check')
    }
    Invoke-FlowStep '前端生产打包 (vp build)' '构建 frontend\dist\ 生产静态产物。' '(cd frontend; vp build)' {
        Invoke-Vp @('build')
    }
    return (Show-FlowSummary '全栈构建检查结果汇总')
}

$script:DevComposeFile = Join-Path (Join-Path $RootDir 'deploy') 'compose.dev.yml'
$script:DevEnvFile = Join-Path $RootDir '.env'

function Test-DevComposeReady {
    if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
        [Console]::Error.WriteLine('✗ 未找到 docker 命令，请先安装 Docker Desktop。')
        return $false
    }
    & docker compose version | Out-Null
    if ($LASTEXITCODE -ne 0) {
        [Console]::Error.WriteLine('✗ 当前 docker 不支持 Compose v2 插件。')
        return $false
    }
    & docker info | Out-Null
    if ($LASTEXITCODE -ne 0) {
        [Console]::Error.WriteLine('✗ Docker Desktop 守护进程未运行，请先启动后重试。')
        return $false
    }
    $envExample = Join-Path $RootDir '.env.example'
    if (-not (Test-Path $script:DevEnvFile) -and (Test-Path $envExample)) {
        Copy-Item $envExample $script:DevEnvFile
        Write-Host ("  ℹ 已从 .env.example 生成 {0}" -f $script:DevEnvFile)
    }
    return $true
}

function Invoke-DevCompose([string[]]$ComposeArgs) {
    & docker compose --env-file $script:DevEnvFile -f $script:DevComposeFile @ComposeArgs
}

function Restart-OrStartDevService([string]$Service) {
    $cid = Invoke-DevCompose @('ps', '-q', $Service)
    if ($LASTEXITCODE -ne 0) { return }
    $cidText = (($cid -join "`n").Trim())
    if (-not [string]::IsNullOrEmpty($cidText)) {
        Invoke-DevCompose @('restart', $Service)
    }
    else {
        Invoke-DevCompose @('up', '-d', '--no-deps', $Service)
    }
}

function Start-RebuiltDevService([string]$Service) {
    Invoke-DevCompose @('up', '-d', '--build', '--wait', $Service)
}

function Invoke-SingleComposeAction([string]$Title, [string]$Desc, [string]$CmdPreview, [scriptblock]$Action) {
    if (-not (Test-DevComposeReady)) { return 2 }
    Reset-Flow 1 $Title '直接作用于 compose.dev.yml 开发全栈容器（保留数据库与持久化数据卷）。'
    Invoke-FlowStep $Title $Desc $CmdPreview $Action
    return (Show-FlowSummary ("{0}结果汇总" -f $Title))
}

function Invoke-ReinstallFrontend {
    if (-not (Test-DevComposeReady)) { return 2 }
    Reset-Flow 3 '重新安装前端依赖并重建启动' '按最新 package.json 与 pnpm-lock.yaml 刷新 rhenium_frontend_node_modules 卷并重启 frontend。'

    Invoke-FlowStep '重建 frontend 开发镜像' '确保容器内系统包与 Node/pnpm 工具链对齐最新 Dockerfile.frontend-dev。' 'docker compose -f deploy/compose.dev.yml build frontend' {
        Invoke-DevCompose @('build', 'frontend')
    }
    Invoke-FlowStep '安装前端依赖 (刷新 node_modules 卷)' '在一次性容器中执行 pnpm install --frozen-lockfile 更新依赖持久卷。' 'docker compose -f deploy/compose.dev.yml run --rm --no-deps frontend pnpm install --frozen-lockfile' {
        Invoke-DevCompose @('run', '--rm', '--no-deps', 'frontend', 'pnpm', 'install', '--frozen-lockfile')
    }
    Invoke-FlowStep '重建并启动 frontend 容器' '使用刷新后的依赖卷重启 Vite+ 热更新开发服务器。' 'docker compose -f deploy/compose.dev.yml up -d --force-recreate --no-deps frontend' {
        Invoke-DevCompose @('up', '-d', '--force-recreate', '--no-deps', 'frontend')
    }
    return (Show-FlowSummary '重新安装前端依赖结果汇总')
}

function Invoke-UpdateAllBusiness {
    if (-not (Test-DevComposeReady)) { return 2 }
    Reset-Flow 5 '一键更新全部业务（契约 -> 后端双服务 -> 前端 -> Nginx）' '同步 API 契约并依次重编重启 rhenium-api / rhenium-judger，再重启 frontend 与 Nginx（保留数据卷）。'

    Invoke-FlowStep '更新并同步 API 契约' '以 Rust 后端为准重新生成 openapi.json、contracts/ts/ 与 schema.d.ts（失败不阻断后续容器构建）。' '.\scripts\sync-contracts.ps1' {
        & (Join-Path $ScriptDir 'sync-contracts.ps1')
    }
    Invoke-FlowStep '重编译并启动 rhenium-api' '顺序重编 API 镜像并等待健康检查通过，避免双 Rust 服务同时编译争抢内存。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-api' {
        Start-RebuiltDevService 'rhenium-api'
    }
    Invoke-FlowStep '重编译并启动 rhenium-judger' '重编 Judger 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-judger' {
        Start-RebuiltDevService 'rhenium-judger'
    }
    Invoke-FlowStep '重启前端容器 (frontend)' '重启 Vite+ 开发容器以刷新配置与新生成的契约类型状态。' 'docker compose -f deploy/compose.dev.yml restart frontend' {
        Restart-OrStartDevService 'frontend'
    }
    Invoke-FlowStep '重启 Nginx 反向代理 (nginx)' '重启 Nginx 以同步最新 dev.conf 路由与上游容器解析。' 'docker compose -f deploy/compose.dev.yml restart nginx' {
        Restart-OrStartDevService 'nginx'
    }
    return (Show-FlowSummary '一键更新全部业务结果汇总')
}

function Invoke-ViewLogs([string]$Title, [string[]]$Services) {
    if (-not (Test-DevComposeReady)) { return 2 }

    $psArgs = @('ps', '-q') + $Services
    $cids = Invoke-DevCompose $psArgs
    $cidsText = (($cids -join "`n").Trim())
    if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrEmpty($cidsText)) {
        [Console]::Error.WriteLine(("✗ 未检测到 {0} 容器（可能尚未启动），请先执行 21) 启动整个业务。" -f ($Services -join ' ')))
        return 1
    }

    Write-Host ("`n{0}{1}[{2}] 最近 100 行日志{3}" -f $BOLD, $CYAN, $Title, $RESET)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
    $tailArgs = @('logs', '--tail=100') + $Services
    Invoke-DevCompose $tailArgs
    if ($LASTEXITCODE -ne 0) { return $LASTEXITCODE }

    if (-not [Console]::IsInputRedirected) {
        $ans = Read-Host "`n是否进入实时滚动跟踪 (-f，按 Ctrl+C 停止跟踪)? [y/N]"
        if ($ans -in @('y', 'Y', 'yes', 'YES')) {
            Write-Host ("{0}正在实时跟踪 {1} 日志（按 Ctrl+C 停止）...{2}`n" -f $DIM, ($Services -join ' '), $RESET)
            $followArgs = @('logs', '--tail=20', '-f') + $Services
            Invoke-DevCompose $followArgs
        }
    }
    return 0
}

function Invoke-StartFullStack {
    if (-not (Test-DevComposeReady)) { return 2 }
    Reset-Flow 1 '启动整个业务（开发全栈 8 容器）' '拉起 4 底座 + API + Judger + 前端 + Nginx（不重复建库灌数、不强制重编镜像）。'
    Invoke-FlowStep '拉起并等待全栈 8 容器就绪' '复用已有镜像与数据卷（首次运行若缺少镜像会自动构建）。' 'docker compose -f deploy/compose.dev.yml up -d --wait' {
        Invoke-DevCompose @('up', '-d', '--wait')
    }
    return (Show-FlowSummary '启动整个业务结果汇总')
}

function Invoke-DbMigrateSeed {
    if (-not (Test-DevComposeReady)) { return 2 }

    $pgUser = 'rhenium'
    $pgDb = 'rhenium'
    if (Test-Path $script:DevEnvFile) {
        foreach ($rawLine in Get-Content -Path $script:DevEnvFile -Encoding UTF8) {
            $line = $rawLine.Trim()
            if ([string]::IsNullOrWhiteSpace($line) -or $line.StartsWith('#')) { continue }
            $eqIdx = $line.IndexOf('=')
            if ($eqIdx -le 0) { continue }
            $k = $line.Substring(0, $eqIdx).Trim()
            $v = $line.Substring($eqIdx + 1).Trim()
            if (($v.StartsWith('"') -and $v.EndsWith('"')) -or ($v.StartsWith("'") -and $v.EndsWith("'"))) {
                if ($v.Length -ge 2) { $v = $v.Substring(1, $v.Length - 2) }
            }
            if ($k -eq 'POSTGRES_USER' -and -not [string]::IsNullOrEmpty($v)) { $pgUser = $v }
            if ($k -eq 'POSTGRES_DB' -and -not [string]::IsNullOrEmpty($v)) { $pgDb = $v }
        }
    }

    $runningServices = Invoke-DevCompose @('ps', '--services', '--filter', 'status=running')
    if ($LASTEXITCODE -ne 0 -or ($runningServices -notcontains 'postgres')) {
        [Console]::Error.WriteLine('✗ postgres 开发容器尚未运行，请先执行 19) 启动基础设施 或 21) 启动整个业务。')
        return 1
    }

    $migSql = Join-Path (Join-Path (Join-Path $RootDir 'db') 'migrations') '0001_init.sql'
    $seedSql = Join-Path (Join-Path (Join-Path $RootDir 'db') 'seed') '001_init_rbac_languages.sql'

    Reset-Flow 1 '容器内幂等初始化数据库' '通过 postgres 容器内 psql 完成首次建表与幂等种子注入，无需宿主机装 sqlx/psql。'

    Invoke-FlowStep '检测并初始化核心表结构' '按版本顺序应用数据库迁移，并为每个成功版本写入账本。' 'scripts\lib\db-migrate.ps1 + docker compose exec postgres psql' {
        Invoke-RheniumDbMigrations (Join-Path (Join-Path $RootDir 'db') 'migrations') $script:DevEnvFile $script:DevComposeFile $pgUser $pgDb
        if ($LASTEXITCODE -ne 0) { return }
        $seedText = ([System.IO.File]::ReadAllText($seedSql, $utf8NoBom)) -replace "`r`n", "`n"
        $seedText | & docker compose --env-file $script:DevEnvFile -f $script:DevComposeFile exec -T postgres psql -v ON_ERROR_STOP=1 -1 -U $pgUser -d $pgDb
    }

    return (Show-FlowSummary '数据库初始化结果汇总')
}

# --- 0) 大白话讲解 ------------------------------------------------------------

function Show-ScriptGuide {
    Write-Host ""
    Write-Host ("{0}========================================================================{1}" -f $CYAN, $RESET)
    Write-Host ("{0}{1}  Rhenium 工具箱大白话讲解（各项干什么、什么时候用）{2}" -f $BOLD, $CYAN, $RESET)
    Write-Host ("{0}========================================================================{1}" -f $CYAN, $RESET)

    Write-Host ("`n{0}一句话选法：{1}" -f $BOLD, $RESET)
    Write-Host ("  - 平时开机只启底座（本地直跑前后端）：跑 {0}[19]/[20]{1} 开关 4 个基础设施容器；" -f $CYAN, $RESET)
    Write-Host ("  - 平时开关整套 Docker 业务（8 容器，不重复建库）：跑 {0}[21]/[22]{1}；首次空库初始化才跑 {0}[25]{1}；" -f $CYAN, $RESET)
    Write-Host ("  - 改完后端接口/业务想直接进容器看效果：懒人跑 {0}[1]{1}，精准只改单个服务跑 {0}[2]/[3]/[4]{1}；" -f $CYAN, $RESET)
    Write-Host ("  - 改前端页面平时会自动热更新，改了 Vite 配置或新装了包才用 {0}[5]/[6]{1}，改 Nginx 跑 {0}[7]{1}；" -f $CYAN, $RESET)
    Write-Host ("  - 服务报错或看启动日志：跑 {0}[8]-[11]{1}；提交代码前做离线快检/全量安检跑 {0}[12]/[13]{1}。" -f $CYAN, $RESET)

    Write-Host ("`n{0}【高频 · 业务容器日常更新与契约】{1}" -f $BOLD, $RESET)
    Write-Host ("  {0}1) 一键更新全部业务{1}  [更新契约 + 重编双后端 + 重启前端 & Nginx]" -f $CYAN, $RESET)
    Write-Host '     改完一整套需求后无脑点它：先更新前后端 API 契约，再按顺序重编译启动 API 与 Judger，'
    Write-Host '     最后重启 frontend 与 Nginx，保留全部数据库和 Redis 数据不丢。'
    Write-Host ("  {0}2) 重编译启动 API{1}     [重编 rhenium-api]" -f $CYAN, $RESET)
    Write-Host '     只改了 API 接口业务时用它：重新编译 rhenium-api 镜像并重启，直到健康检查通过。'
    Write-Host ("  {0}3) 重编译启动 Judger{1}  [重编 rhenium-judger]" -f $CYAN, $RESET)
    Write-Host '     只改了判题服务或沙箱交互代码时用它：重新编译 rhenium-judger 镜像并重启等待就绪。'
    Write-Host ("  {0}4) 更新 API 契约{1}      [会更新契约文件]" -f $CYAN, $RESET)
    Write-Host '     本项目的接口定义以 Rust 后端为准。改完接口路径/参数/返回后跑它，会重新生成 openapi.json、'
    Write-Host '     contracts\ts\ 和前端 schema.d.ts，展示变更 diff 并校验一次一致性。'
    Write-Host ("  {0}5) 重启前端容器{1}      [restart frontend]" -f $CYAN, $RESET)
    Write-Host '     平时前端源码改完即热更新；如果改了 vite.config.ts 或前端开发服务卡住，用它重启即可。'
    Write-Host ("  {0}6) 重新安装前端{1}      [重刷 node_modules 卷 + 重建容器]" -f $CYAN, $RESET)
    Write-Host '     改了 package.json / pnpm-lock.yaml 新增依赖，或容器依赖损坏时，用它刷新持久卷并重启。'
    Write-Host ("  {0}7) 重启 Nginx{1}        [restart nginx]" -f $CYAN, $RESET)
    Write-Host '     修改了 deploy\nginx\dev.conf 反向代理规则后，用它重启 Nginx 生效。'

    Write-Host ("`n{0}【高频 · 业务容器日志查看】{1}" -f $BOLD, $RESET)
    Write-Host ("  {0}8) 查看 API 日志 / 9) 查看 Judger 日志 / 10) 查看前端日志 / 11) 三服务聚合日志{1}" -f $CYAN, $RESET)
    Write-Host '     先直接打印最近 100 行日志方便快速排错；接着会询问是否进入实时滚动跟踪 (-f)。'

    Write-Host ("`n{0}【中频 · 代码质量、构建与 OpenSpec 检查】{1}" -f $BOLD, $RESET)
    Write-Host ("  {0}12) 日常离线快检{1}     [只看不改]：Clippy + cargo test + 契约校验 + 前端 check/test。" -f $CYAN, $RESET)
    Write-Host ("  {0}13) 全栈全面检查流{1}   [只看不改]：14 步大体检（含 OpenSpec、Rust 8 项安全依赖审计、前端全套）。" -f $CYAN, $RESET)
    Write-Host ("  {0}14) API 契约只读校验{1} [只看不改]：检查“后端改了但忘了同步契约给前端”，绝不改仓库文件。" -f $CYAN, $RESET)
    Write-Host ("  {0}15) Rust 自动格式化{1}  [会改 .rs]：一键整理全仓库 Rust 缩进与排版并复查。" -f $CYAN, $RESET)
    Write-Host ("  {0}16) 全栈构建检查{1}     [本地编产物]：宿主机跑 Release 后端 + 契约 + 前端 build。" -f $CYAN, $RESET)
    Write-Host ("  {0}17) OpenSpec 严格校验 / 18) OpenSpec 状态总览{1}：检查需求规格格式或看变更进度。" -f $CYAN, $RESET)

    Write-Host ("`n{0}【低频 · Docker 容器开关与本地初始化】{1}" -f $BOLD, $RESET)
    Write-Host ("  {0}19) 启动基础设施{1}    ：仅拉起 Postgres / Redis / RabbitMQ / go-judge 4 底座，不跑建库灌数。" -f $CYAN, $RESET)
    Write-Host ("  {0}20) 停用基础设施{1}    ：安全停用 4 底座容器，保留数据库/缓存数据卷。" -f $CYAN, $RESET)
    Write-Host ("  {0}21) 启动整个业务{1}    ：拉起开发全栈 8 容器（4 底座 + API + Judger + 前端 + Nginx），不重复建库。" -f $CYAN, $RESET)
    Write-Host ("  {0}22) 停用整个业务{1}    ：安全停用全栈容器与网络，保留全部数据卷与宿主机 HOST_DATA_DIR。" -f $CYAN, $RESET)
    Write-Host ("  {0}23) 彻底卸载全栈{1}    ：删除全部容器、网络与持久化数据卷（需确认，宿主机 HOST_DATA_DIR 不受影响）。" -f $CYAN, $RESET)
    Write-Host ("  {0}24) 初始化本地依赖{1}  ：宿主机首次配置检查 + 复制 .env + 安装前端依赖。" -f $CYAN, $RESET)
    Write-Host ("  {0}25) 数据库建表与种子{1}：连接运行中的 Postgres 容器幂等建表与导入默认配置/语言种子（按需手动跑）。" -f $CYAN, $RESET)

    Write-Host ("`n{0}小贴士：{1}" -f $DIM, $RESET)
    Write-Host '  - Windows 11 上推荐直接双击或执行 .\scripts\rhenium.cmd（无需手动绕过 PowerShell 执行策略）。'
    Write-Host '  - 想保存一份文字版讲解，可执行：.\scripts\rhenium.ps1 guide > scripts-guide.md'
    Write-Host ("{0}========================================================================{1}" -f $CYAN, $RESET)
    return 0
}

# --- 菜单与入口路由 -----------------------------------------------------------

function Show-Menu {
    Write-Host ""
    Write-Host ("{0}========================================================================{1}" -f $CYAN, $RESET)
    Write-Host ("{0}{1}  Rhenium 开发与容器运维工具箱（Windows 11）{2}" -f $BOLD, $CYAN, $RESET)
    Write-Host ("{0}========================================================================{1}" -f $CYAN, $RESET)
    Write-Host ("  {0}仓库目录:{1} {2}`n" -f $DIM, $RESET, $RootDir)

    Write-Host ("  {0}【高频 · 业务容器更新与契约】（改代码后进容器看效果）{1}" -f $BOLD, $RESET)
    Write-Host ("    {0}1){1} 一键更新全部业务 (更新契约 -> 重编 API & Judger -> 重启前端 & Nginx)" -f $CYAN, $RESET)
    Write-Host ("    {0}2){1} 重编译启动 API   (up -d --build --wait rhenium-api)" -f $CYAN, $RESET)
    Write-Host ("    {0}3){1} 重编译启动 Judger(up -d --build --wait rhenium-judger)" -f $CYAN, $RESET)
    Write-Host ("    {0}4){1} 更新 API 契约    (sync 生成更新 -> git diff 预览 -> verify 只读复核)" -f $CYAN, $RESET)
    Write-Host ("    {0}5){1} 重启前端容器     (restart frontend，Vite 配置变动后使用)" -f $CYAN, $RESET)
    Write-Host ("    {0}6){1} 重新安装前端     (重建镜像 + 刷新 node_modules 卷 + 重建启动 frontend)" -f $CYAN, $RESET)
    Write-Host ("    {0}7){1} 重启 Nginx       (restart nginx，路由 dev.conf 变动后使用)" -f $CYAN, $RESET)

    Write-Host ("`n  {0}【高频 · 业务容器日志】（先看最近 100 行，可选 -f 实时跟踪）{1}" -f $BOLD, $RESET)
    Write-Host ("    {0}8){1} 查看 API 日志    (rhenium-api)" -f $CYAN, $RESET)
    Write-Host ("    {0}9){1} 查看 Judger 日志 (rhenium-judger)" -f $CYAN, $RESET)
    Write-Host ("   {0}10){1} 查看前端日志     (frontend)" -f $CYAN, $RESET)
    Write-Host ("   {0}11){1} 三服务聚合日志   (rhenium-api + rhenium-judger + frontend 同屏查看)" -f $CYAN, $RESET)

    Write-Host ("`n  {0}【中频 · 代码质量、构建与 OpenSpec 检查】{1}" -f $BOLD, $RESET)
    Write-Host ("   {0}12){1} 日常离线快检     (Clippy + cargo test + 契约 + 前端 check/test)" -f $CYAN, $RESET)
    Write-Host ("   {0}13){1} 全栈全面检查流   (OpenSpec + Rust 8 项全面体检 + 契约 + 前端全套，14 步)" -f $CYAN, $RESET)
    Write-Host ("   {0}14){1} API 契约只读校验 (.\scripts\verify-contracts.ps1 不改动工作区)" -f $CYAN, $RESET)
    Write-Host ("   {0}15){1} Rust 自动格式化  (cargo fmt 原地格式化源码并复查)" -f $CYAN, $RESET)
    Write-Host ("   {0}16){1} 全栈构建检查     (Release 后端 + 契约校验 + 前端 build)" -f $CYAN, $RESET)
    Write-Host ("   {0}17){1} OpenSpec 严格校验(validate --all --strict + --archived)" -f $CYAN, $RESET)
    Write-Host ("   {0}18){1} OpenSpec 状态总览(doctor + status + list)" -f $CYAN, $RESET)

    Write-Host ("`n  {0}【低频 · Docker 容器开关与本地初始化】{1}" -f $BOLD, $RESET)
    Write-Host ("   {0}19){1} 启动基础设施     (仅启 Postgres+Redis+RabbitMQ+go-judge 4 底座，不建库)" -f $CYAN, $RESET)
    Write-Host ("   {0}20){1} 停用基础设施     (停用 4 底座容器，保留数据库/缓存卷)" -f $CYAN, $RESET)
    Write-Host ("   {0}21){1} 启动整个业务     (启全栈 8 容器：4底座+双后端+前端+Nginx，不重复建库)" -f $CYAN, $RESET)
    Write-Host ("   {0}22){1} 停用整个业务     (安全停用全栈容器，保留数据卷与宿主机数据目录)" -f $CYAN, $RESET)
    Write-Host ("   {0}23){1} 彻底卸载全栈     (删除全栈容器、网络及数据卷，带二次确认)" -f $CYAN, $RESET)
    Write-Host ("   {0}24){1} 初始化本地依赖   (.\scripts\bootstrap-dev.ps1)" -f $CYAN, $RESET)
    Write-Host ("   {0}25){1} 数据库建表与种子 (容器内 psql 幂等初始化，按需单独运行)" -f $CYAN, $RESET)

    Write-Host ("`n  {0}【说明与退出】{1}" -f $BOLD, $RESET)
    Write-Host ("    {0}0){1} 生成脚本讲解     (大白话说明 1-25 项各干什么、什么时候用)" -f $CYAN, $RESET)
    Write-Host ("    {0}q){1} 退出工具箱" -f $DIM, $RESET)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
}

function Invoke-MenuChoice([string]$Choice) {
    switch ($Choice) {
        '0'  { return (Show-ScriptGuide) }
        '1'  { return (Invoke-UpdateAllBusiness) }
        '2'  { return (Invoke-SingleComposeAction '重编译并启动 API' '重编译 rhenium-api 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-api' { Start-RebuiltDevService 'rhenium-api' }) }
        '3'  { return (Invoke-SingleComposeAction '重编译并启动 Judger' '重编译 rhenium-judger 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-judger' { Start-RebuiltDevService 'rhenium-judger' }) }
        '4'  { return (Invoke-ContractsGenerateAndVerify $true) }
        '5'  { return (Invoke-SingleComposeAction '重启前端容器' '重启 frontend (Vite+) 容器使配置变更生效。' 'docker compose -f deploy/compose.dev.yml restart frontend' { Restart-OrStartDevService 'frontend' }) }
        '6'  { return (Invoke-ReinstallFrontend) }
        '7'  { return (Invoke-SingleComposeAction '重启 Nginx 容器' '重启 nginx 容器使代理规则变更生效。' 'docker compose -f deploy/compose.dev.yml restart nginx' { Restart-OrStartDevService 'nginx' }) }
        '8'  { return (Invoke-ViewLogs 'rhenium-api' @('rhenium-api')) }
        '9'  { return (Invoke-ViewLogs 'rhenium-judger' @('rhenium-judger')) }
        '10' { return (Invoke-ViewLogs 'frontend' @('frontend')) }
        '11' { return (Invoke-ViewLogs 'api + judger + frontend' @('rhenium-api', 'rhenium-judger', 'frontend')) }
        '12' { return (Invoke-QuickCheckFlow) }
        '13' { return (Invoke-ComprehensiveCheckFlow) }
        '14' { & (Join-Path $ScriptDir 'verify-contracts.ps1'); return $LASTEXITCODE }
        '15' { return (Invoke-RustFmtFix) }
        '16' { return (Invoke-BuildFlow) }
        '17' { return (Invoke-OpenSpecValidateBoth) }
        '18' { return (Invoke-OpenSpecOverview) }
        '19' { & (Join-Path $ScriptDir 'infra-up.ps1') -InfraOnly -SkipDb; return $LASTEXITCODE }
        '20' { & (Join-Path $ScriptDir 'infra-down.ps1') -InfraOnly; return $LASTEXITCODE }
        '21' { return (Invoke-StartFullStack) }
        '22' { & (Join-Path $ScriptDir 'infra-down.ps1'); return $LASTEXITCODE }
        '23' { & (Join-Path $ScriptDir 'infra-down.ps1') -Purge; return $LASTEXITCODE }
        '24' { & (Join-Path $ScriptDir 'bootstrap-dev.ps1'); return $LASTEXITCODE }
        '25' { return (Invoke-DbMigrateSeed) }
        'q'    { return 99 }
        'Q'    { return 99 }
        'exit' { return 99 }
        default {
            Write-Host ("{0}无效选项：{1}（请输入 0-25，或 q 退出）{2}" -f $RED, $Choice, $RESET)
            return 2
        }
    }
}

function Start-InteractiveMenu {
    while ($true) {
        Show-Menu
        $choice = Read-Host '请选择要执行的操作 [0-25, q 退出]'
        if ($null -eq $choice) { break }
        $choice = $choice.Trim()

        $rc = Invoke-MenuChoice $choice
        if ($rc -eq 99) {
            Write-Host '已退出 Rhenium 工具箱。'
            break
        }
        if ($rc -eq 0) {
            Write-Host ("`n{0}✓ 所选任务执行完成（退出码 0）。{1}" -f $GREEN, $RESET)
        }
        else {
            Write-Host ("`n{0}✗ 所选任务退出状态：{1}。{2}" -f $RED, $rc, $RESET)
        }

        if (-not [Console]::IsInputRedirected) {
            $next = Read-Host "`n按回车返回菜单（输入 q 后回车退出）"
            if ($null -eq $next -or $next -in @('q', 'Q')) { break }
        }
    }
    return 0
}

Push-Location $RootDir
try {
    switch ($Command) {
        'menu'               { exit (Start-InteractiveMenu) }
        'guide'              { exit (Show-ScriptGuide) }
        'update'             { exit (Invoke-UpdateAllBusiness) }
        'update-api'         { exit (Invoke-SingleComposeAction '重编译并启动 API' '重编译 rhenium-api 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-api' { Start-RebuiltDevService 'rhenium-api' }) }
        'update-judger'      { exit (Invoke-SingleComposeAction '重编译并启动 Judger' '重编译 rhenium-judger 镜像并等待健康检查通过。' 'docker compose -f deploy/compose.dev.yml up -d --build --wait rhenium-judger' { Start-RebuiltDevService 'rhenium-judger' }) }
        'restart-frontend'   { exit (Invoke-SingleComposeAction '重启前端容器' '重启 frontend (Vite+) 容器使配置变更生效。' 'docker compose -f deploy/compose.dev.yml restart frontend' { Restart-OrStartDevService 'frontend' }) }
        'reinstall-frontend' { exit (Invoke-ReinstallFrontend) }
        'restart-nginx'      { exit (Invoke-SingleComposeAction '重启 Nginx 容器' '重启 nginx 容器使代理规则变更生效。' 'docker compose -f deploy/compose.dev.yml restart nginx' { Restart-OrStartDevService 'nginx' }) }
        'logs-api'           { exit (Invoke-ViewLogs 'rhenium-api' @('rhenium-api')) }
        'logs-judger'        { exit (Invoke-ViewLogs 'rhenium-judger' @('rhenium-judger')) }
        'logs-frontend'      { exit (Invoke-ViewLogs 'frontend' @('frontend')) }
        'logs'               { exit (Invoke-ViewLogs 'api + judger + frontend' @('rhenium-api', 'rhenium-judger', 'frontend')) }
        'flow'               { exit (Invoke-ComprehensiveCheckFlow) }
        'check'              { exit (Invoke-QuickCheckFlow) }
        'contracts-sync'     { exit (Invoke-ContractsGenerateAndVerify $false) }
        'contracts'          { & (Join-Path $ScriptDir 'verify-contracts.ps1'); exit $LASTEXITCODE }
        'fmt'                { exit (Invoke-RustFmtFix) }
        'openspec'           { exit (Invoke-OpenSpecValidateBoth) }
        'build'              { exit (Invoke-BuildFlow) }
        'infra-only-up'      { & (Join-Path $ScriptDir 'infra-up.ps1') -InfraOnly -SkipDb; exit $LASTEXITCODE }
        'infra-only-down'    { & (Join-Path $ScriptDir 'infra-down.ps1') -InfraOnly; exit $LASTEXITCODE }
        'stack-up'           { exit (Invoke-StartFullStack) }
        'stack-down'         { & (Join-Path $ScriptDir 'infra-down.ps1'); exit $LASTEXITCODE }
        'infra-up'           { & (Join-Path $ScriptDir 'infra-up.ps1'); exit $LASTEXITCODE }
        'infra-down'         { & (Join-Path $ScriptDir 'infra-down.ps1'); exit $LASTEXITCODE }
        'infra-purge'        { & (Join-Path $ScriptDir 'infra-down.ps1') -Purge; exit $LASTEXITCODE }
        'db-init'            { exit (Invoke-DbMigrateSeed) }
        '-h'             { Show-Usage; exit 0 }
        '--help'         { Show-Usage; exit 0 }
        '-Help'          { Show-Usage; exit 0 }
        '/?'             { Show-Usage; exit 0 }
        default {
            [Console]::Error.WriteLine("未知命令：$Command。使用 --help 查看用法。")
            exit 2
        }
    }
}
finally {
    Pop-Location
}
