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
  guide           打印全脚本大白话讲解（讲述各项检查内容与用途）
  flow            全栈全面检查流（OpenSpec + Rust 8 项全面体检 + 契约校验 + 前端 check/test/build）
  check           日常离线快检（Clippy + cargo test + 契约校验 + 前端 check/test）
  contracts-sync  API 契约生成并校验（写入生成契约 -> 查看 git 变更 -> 只读复核一致性）
  contracts       API 契约只读校验（verify-contracts.ps1，不修改工作区）
  fmt             Rust 原地格式化并复查格式
  openspec        OpenSpec 严格合规校验（validate --all --strict + --archived）
  build           全栈构建检查（后端 Release + 契约校验 + 前端 check/build）
  infra-up        一键构建并启动开发全栈（8 容器：Nginx/前端/双后端/底座）+ 建库（infra-up.ps1）
  infra-down      安全停用开发全栈容器（保留数据卷，infra-down.ps1）
  infra-purge     彻底卸载开发全栈容器与全部持久卷（infra-down.ps1 --purge）
  db-init         在运行中的 Postgres 容器内幂等建表并注入种子数据
  menu            进入交互式菜单
  -h, --help      显示本帮助信息并退出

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
$BackendDir = Join-Path $RootDir 'backend'
$Manifest = Join-Path $BackendDir 'Cargo.toml'
$FrontendDir = Join-Path $RootDir 'frontend'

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
    Invoke-FlowStep '依赖策略检查 (cargo-deny)' '依据 backend\deny.toml 校验公告、禁用项与来源（跳过 licenses）。' 'cargo deny --manifest-path backend/Cargo.toml --locked check --hide-inclusion-graph advisories bans sources' {
        & cargo deny --manifest-path $Manifest --locked check --hide-inclusion-graph advisories bans sources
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

function Invoke-DbMigrateSeed {
    $composeFile = Join-Path (Join-Path $RootDir 'deploy') 'compose.dev.yml'
    $envPath = Join-Path $RootDir '.env'
    $envExample = Join-Path $RootDir '.env.example'

    if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
        [Console]::Error.WriteLine('✗ Docker 不可用，无法执行容器内数据库初始化。')
        return 2
    }
    & docker info | Out-Null
    if ($LASTEXITCODE -ne 0) {
        [Console]::Error.WriteLine('✗ Docker Desktop 守护进程未运行，请先启动后重试。')
        return 2
    }

    if (-not (Test-Path $envPath) -and (Test-Path $envExample)) {
        Copy-Item $envExample $envPath
    }

    $pgUser = 'rhenium'
    $pgDb = 'rhenium'
    if (Test-Path $envPath) {
        foreach ($rawLine in Get-Content -Path $envPath -Encoding UTF8) {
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

    $runningServices = & docker compose --env-file $envPath -f $composeFile ps --services --filter 'status=running'
    if ($LASTEXITCODE -ne 0 -or ($runningServices -notcontains 'postgres')) {
        [Console]::Error.WriteLine('✗ postgres 开发容器尚未运行，请先执行 9) 一键启动开发底座。')
        return 1
    }

    $migSql = Join-Path (Join-Path (Join-Path $RootDir 'db') 'migrations') '0001_init.sql'
    $seedSql = Join-Path (Join-Path (Join-Path $RootDir 'db') 'seed') '001_init_rbac_languages.sql'

    Reset-Flow 2 '容器内幂等初始化数据库' '通过 postgres 容器内 psql 完成首次建表与幂等种子注入，无需宿主机装 sqlx/psql。'

    Invoke-FlowStep '检测并初始化核心表结构' '空库导入 db\migrations\0001_init.sql，已有库保留数据。' 'docker compose exec -T postgres psql < db/migrations/0001_init.sql' {
        $existsRaw = & docker compose --env-file $envPath -f $composeFile exec -T postgres psql -v ON_ERROR_STOP=1 -U $pgUser -d $pgDb -tAc "SELECT to_regclass('public.user_account');"
        if ($LASTEXITCODE -ne 0) { return }
        $exists = (($existsRaw -join "`n").Trim())
        if ([string]::IsNullOrEmpty($exists)) {
            $sqlText = ([System.IO.File]::ReadAllText($migSql, $utf8NoBom)) -replace "`r`n", "`n"
            $sqlText | & docker compose --env-file $envPath -f $composeFile exec -T postgres psql -v ON_ERROR_STOP=1 -U $pgUser -d $pgDb
        }
        else {
            Write-Host '  ℹ 表 user_account 已存在，跳过 0001_init.sql 建表（保留已有数据）。'
        }
    }

    Invoke-FlowStep '注入幂等初始化种子数据' '导入角色、系统配置与默认语言（ON CONFLICT DO NOTHING）。' 'docker compose exec -T postgres psql < db/seed/001_init_rbac_languages.sql' {
        $seedText = ([System.IO.File]::ReadAllText($seedSql, $utf8NoBom)) -replace "`r`n", "`n"
        $seedText | & docker compose --env-file $envPath -f $composeFile exec -T postgres psql -v ON_ERROR_STOP=1 -U $pgUser -d $pgDb
    }

    return (Show-FlowSummary '数据库初始化结果汇总')
}

# --- 0) 大白话讲解 ------------------------------------------------------------

function Show-ScriptGuide {
    Write-Host ""
    Write-Host ("{0}========================================================================{1}" -f $CYAN, $RESET)
    Write-Host ("{0}{1}  Rhenium 工具箱大白话讲解（各项查什么、用来干嘛）{2}" -f $BOLD, $CYAN, $RESET)
    Write-Host ("{0}========================================================================{1}" -f $CYAN, $RESET)

    Write-Host ("`n{0}一句话选法：{1}" -f $BOLD, $RESET)
    Write-Host ("  - 改完代码准备提交前，跑 {0}[1]{1} 把全栈安检全部过一遍；" -f $CYAN, $RESET)
    Write-Host ("  - 断网/赶时间只想快速自测代码逻辑，跑 {0}[2]{1}；" -f $CYAN, $RESET)
    Write-Host ("  - 只要动了后端接口路径、请求参数、返回字段或错误码，跑 {0}[3]{1} 同步给前端。" -f $CYAN, $RESET)

    Write-Host ("`n{0}【高频 · 日常开发检查与契约】{1}" -f $BOLD, $RESET)
    Write-Host ("  {0}1) 全栈全面检查流{1}  [只看不改]" -f $CYAN, $RESET)
    Write-Host '     用来给整套项目做一次“全身大体检”，一共 14 步：'
    Write-Host '     - 查需求规范（1-2步）：OpenSpec 规格和已归档任务写法合不合规、任务有没有勾完。'
    Write-Host '     - 查后端代码（3-6步）：Rust 代码格式齐不齐、Clippy 有没有隐患写法、能不能编译、单元测试过不过。'
    Write-Host '     - 查后端依赖（7-10步）：更新并扫描 RustSec 已知安全漏洞（需联网）、禁用包/来源风险、疑似多余依赖。'
    Write-Host '     - 查接口对齐（11步）：确认后端代码和已提交的 OpenAPI / TS 类型文件完全一致。'
    Write-Host '     - 查前端代码（12-14步）：检查代码格式、语法/TS类型错误、前端单元测试、以及能否成功打包。'
    Write-Host ("  {0}2) 日常离线快检{1}    [只看不改]" -f $CYAN, $RESET)
    Write-Host '     相当于简化版体检，去掉了耗时的打包和需联网的安全库扫描，只查 Clippy、Rust 测试、'
    Write-Host '     契约比对和前端检查/单测。平常写完一小段代码随时跑，最快几秒钟就能出结果。'
    Write-Host ("  {0}3) API 契约生成与校验{1}  [会更新契约文件]" -f $CYAN, $RESET)
    Write-Host '     本项目的接口定义以 Rust 后端为准。改完接口后跑它，会自动重新生成 openapi.json、'
    Write-Host '     contracts\ts\ 和前端的 schema.d.ts，再顺手帮你展示改了哪些文件并校验一次一致性。'
    Write-Host ("  {0}4) API 契约只读校验{1}  [只看不改]" -f $CYAN, $RESET)
    Write-Host '     专门抓“后端接口改了但忘了同步契约给前端”的问题。只生成到临时目录比对，绝不乱改你仓库里的文件。'
    Write-Host ("  {0}5) Rust 自动格式化{1}   [会修改 .rs 格式]" -f $CYAN, $RESET)
    Write-Host '     按项目统一的缩进、换行宽度自动帮你把所有 Rust 代码排版整理好，顺便复查确认格式全部达标。'

    Write-Host ("`n{0}【中频 · 规范校验、构建与本地底座】{1}" -f $BOLD, $RESET)
    Write-Host ("  {0}6) OpenSpec 严格校验{1}  [只看不改]" -f $CYAN, $RESET)
    Write-Host '     如果你写了新的 OpenSpec 需求/变更提案，用它检查格式对不对、归档的 Change 任务是不是都打勾了。'
    Write-Host ("  {0}7) OpenSpec 状态总览{1}  [只看不改]" -f $CYAN, $RESET)
    Write-Host '     查看当前 OpenSpec 环境正不正常、有哪些进行中的需求变更，方便开工前看进度。'
    Write-Host ("  {0}8) 全栈构建检查{1}      [生成构建产物]" -f $CYAN, $RESET)
    Write-Host '     真刀真枪以 Release 模式编译 API 和判题服务，并做前端正式打包（注意这一项不跑前端单测）。'
    Write-Host ("  {0}9) 一键启动开发全栈+建库{1} [启动 8 容器 + 等待健康 + 首次自动建表灌数]" -f $CYAN, $RESET)
    Write-Host '     构建并拉起 Nginx + 前端(Vite+ 热更新) + rhenium-api + rhenium-judger + Postgres +'
    Write-Host '     Redis + RabbitMQ + go-judge 共 8 个容器（默认绑定 127.0.0.1），等待就绪后自动建表灌种子。'
    Write-Host ("  {0}10) 安全停用开发全栈{1}  [保留数据卷]" -f $CYAN, $RESET)
    Write-Host '     关闭并移除全部开发容器和网络，但保留数据库/Redis/RabbitMQ/共享文件等持久卷，下次秒恢复。'
    Write-Host ("  {0}11) 彻底卸载开发全栈{1}  [会清数据卷，需确认]" -f $CYAN, $RESET)
    Write-Host '     停止并删除全部开发容器、网络和持久化数据卷（含共享上传卷/容器依赖卷），适合彻底重置环境。'

    Write-Host ("`n{0}【低频 · 环境初始化与数据库运维】{1}" -f $BOLD, $RESET)
    Write-Host ("  {0}12) 初始化本地依赖{1}   [首次用]" -f $CYAN, $RESET)
    Write-Host '     新拉代码或新电脑用：检查 cargo/rustc/pnpm 齐不齐、自动复制 .env 配置文件并安装前端依赖。'
    Write-Host ("  {0}13) 容器内数据库建表与种子{1} [无需本机装 psql/sqlx]" -f $CYAN, $RESET)
    Write-Host '     直接连接运行中的 Postgres 容器：空库时执行 0001_init.sql 建表，并幂等导入默认角色、配置与语言数据。'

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
    Write-Host ("{0}{1}  Rhenium 开发检查与常用工具箱（Windows 11）{2}" -f $BOLD, $CYAN, $RESET)
    Write-Host ("{0}========================================================================{1}" -f $CYAN, $RESET)
    Write-Host ("  {0}仓库目录:{1} {2}`n" -f $DIM, $RESET, $RootDir)

    Write-Host ("  {0}【高频 · 日常开发检查与契约】{1}" -f $BOLD, $RESET)
    Write-Host ("    {0}1){1} 全栈全面检查流   (OpenSpec + Rust 8 项全面体检 + 契约 + 前端全套，14 步只读)" -f $CYAN, $RESET)
    Write-Host ("    {0}2){1} 日常离线快检     (Clippy + cargo test + 契约校验 + 前端 check/test，5 步汇总)" -f $CYAN, $RESET)
    Write-Host ("    {0}3){1} API 契约生成与校验 (sync 生成更新 -> git diff 预览 -> verify 只读复核)" -f $CYAN, $RESET)
    Write-Host ("    {0}4){1} API 契约只读校验  (.\scripts\verify-contracts.ps1 不改动工作区)" -f $CYAN, $RESET)
    Write-Host ("    {0}5){1} Rust 自动格式化   (cargo fmt 原地格式化源码并复查)" -f $CYAN, $RESET)

    Write-Host ("`n  {0}【中频 · 规范校验、构建与本地底座】{1}" -f $BOLD, $RESET)
    Write-Host ("    {0}6){1} OpenSpec 严格校验 (validate --all --strict + --archived)" -f $CYAN, $RESET)
    Write-Host ("    {0}7){1} OpenSpec 状态总览 (doctor + status + list)" -f $CYAN, $RESET)
    Write-Host ("    {0}8){1} 全栈构建检查     (Release 后端 + 契约校验 + 前端 build，4 步汇总)" -f $CYAN, $RESET)
    Write-Host ("    {0}9){1} 一键启动开发全栈 (Nginx+前端+双后端+4底座 8 容器 + 建库灌数)" -f $CYAN, $RESET)
    Write-Host ("   {0}10){1} 安全停用开发全栈 (停用全栈容器，保留数据库/缓存/共享文件卷)" -f $CYAN, $RESET)
    Write-Host ("   {0}11){1} 彻底卸载开发全栈 (删除全栈容器、网络及全部数据卷，带二次确认)" -f $CYAN, $RESET)

    Write-Host ("`n  {0}【低频 · 环境初始化与数据库运维】{1}" -f $BOLD, $RESET)
    Write-Host ("   {0}12){1} 初始化本地依赖   (.\scripts\bootstrap-dev.ps1)" -f $CYAN, $RESET)
    Write-Host ("   {0}13){1} 数据库建表与种子 (容器内 psql 幂等初始化，无需本机装 sqlx)" -f $CYAN, $RESET)

    Write-Host ("`n  {0}【说明与退出】{1}" -f $BOLD, $RESET)
    Write-Host ("    {0}0){1} 生成脚本讲解     (大白话说明 1-13 项各查了什么、分别用来干嘛)" -f $CYAN, $RESET)
    Write-Host ("    {0}q){1} 退出工具箱" -f $DIM, $RESET)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
}

function Invoke-MenuChoice([string]$Choice) {
    switch ($Choice) {
        '0'  { return (Show-ScriptGuide) }
        '1'  { return (Invoke-ComprehensiveCheckFlow) }
        '2'  { return (Invoke-QuickCheckFlow) }
        '3'  { return (Invoke-ContractsGenerateAndVerify $true) }
        '4'  { & (Join-Path $ScriptDir 'verify-contracts.ps1'); return $LASTEXITCODE }
        '5'  { return (Invoke-RustFmtFix) }
        '6'  { return (Invoke-OpenSpecValidateBoth) }
        '7'  { return (Invoke-OpenSpecOverview) }
        '8'  { return (Invoke-BuildFlow) }
        '9'  { & (Join-Path $ScriptDir 'infra-up.ps1'); return $LASTEXITCODE }
        '10' { & (Join-Path $ScriptDir 'infra-down.ps1'); return $LASTEXITCODE }
        '11' { & (Join-Path $ScriptDir 'infra-down.ps1') -Purge; return $LASTEXITCODE }
        '12' { & (Join-Path $ScriptDir 'bootstrap-dev.ps1'); return $LASTEXITCODE }
        '13' { return (Invoke-DbMigrateSeed) }
        'q'    { return 99 }
        'Q'    { return 99 }
        'exit' { return 99 }
        default {
            Write-Host ("{0}无效选项：{1}（请输入 0-13，或 q 退出）{2}" -f $RED, $Choice, $RESET)
            return 2
        }
    }
}

function Start-InteractiveMenu {
    while ($true) {
        Show-Menu
        $choice = Read-Host '请选择要执行的操作 [0-13, q 退出]'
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
        'menu'           { exit (Start-InteractiveMenu) }
        'guide'          { exit (Show-ScriptGuide) }
        'flow'           { exit (Invoke-ComprehensiveCheckFlow) }
        'check'          { exit (Invoke-QuickCheckFlow) }
        'contracts-sync' { exit (Invoke-ContractsGenerateAndVerify $false) }
        'contracts'      { & (Join-Path $ScriptDir 'verify-contracts.ps1'); exit $LASTEXITCODE }
        'fmt'            { exit (Invoke-RustFmtFix) }
        'openspec'       { exit (Invoke-OpenSpecValidateBoth) }
        'build'          { exit (Invoke-BuildFlow) }
        'infra-up'       { & (Join-Path $ScriptDir 'infra-up.ps1'); exit $LASTEXITCODE }
        'infra-down'     { & (Join-Path $ScriptDir 'infra-down.ps1'); exit $LASTEXITCODE }
        'infra-purge'    { & (Join-Path $ScriptDir 'infra-down.ps1') -Purge; exit $LASTEXITCODE }
        'db-init'        { exit (Invoke-DbMigrateSeed) }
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
