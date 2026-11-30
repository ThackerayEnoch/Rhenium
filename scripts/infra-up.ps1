[CmdletBinding()]
param(
    [switch]$SkipDb,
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
Rhenium 开发级 Docker 全栈一键启动与初始化脚本（Windows 11 / PowerShell）

用法：
  .\scripts\infra-up.ps1 [-SkipDb | --skip-db] [-InfraOnly | --infra-only] [--help]

选项：
  (默认)         构建并启动全部 8 个开发容器（基础设施 + 两个后端 + 前端 + Nginx）
                 等待就绪后幂等初始化数据库表与种子
  --infra-only   仅启动 4 个基础容器（Postgres / Redis / RabbitMQ / go-judge），不启业务服务
  --skip-db      仅启动并等待容器就绪，不执行数据库建表与种子导入
  -h, --help     显示本帮助信息并退出

环境变量与退出码：
  NO_COLOR=1     关闭终端 ANSI 颜色（重定向输出时自动关闭）
  退出码         0 = 启动与初始化完成 | 1 = 启动或初始化失败 | 2 = 参数错误
"@ | Write-Host
}

$skipDbFlag = [bool]$SkipDb
$infraOnlyFlag = [bool]$InfraOnly
foreach ($arg in $ExtraArgs) {
    switch ($arg) {
        '--skip-db'    { $skipDbFlag = $true }
        '--infra-only' { $infraOnlyFlag = $true }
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
$EnvExample = Join-Path $RootDir '.env.example'
$MigrationSql = Join-Path (Join-Path (Join-Path $RootDir 'db') 'migrations') '0001_init.sql'
$SeedSql = Join-Path (Join-Path (Join-Path $RootDir 'db') 'seed') '001_init_rbac_languages.sql'

$UseColor = (-not [Console]::IsOutputRedirected) -and ([string]::IsNullOrEmpty($env:NO_COLOR))
$Esc = [char]27
$BOLD   = if ($UseColor) { "$Esc[1m" }  else { '' }
$DIM    = if ($UseColor) { "$Esc[2m" }  else { '' }
$GREEN  = if ($UseColor) { "$Esc[32m" } else { '' }
$RED    = if ($UseColor) { "$Esc[31m" } else { '' }
$YELLOW = if ($UseColor) { "$Esc[33m" } else { '' }
$CYAN   = if ($UseColor) { "$Esc[36m" } else { '' }
$RESET  = if ($UseColor) { "$Esc[0m" }  else { '' }

$TotalSteps = 4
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

function Read-DotEnvMap([string]$Path) {
    $map = @{}
    if (Test-Path $Path) {
        foreach ($rawLine in Get-Content -Path $Path -Encoding UTF8) {
            $line = $rawLine.Trim()
            if ([string]::IsNullOrWhiteSpace($line) -or $line.StartsWith('#')) { continue }
            $eqIdx = $line.IndexOf('=')
            if ($eqIdx -le 0) { continue }
            $k = $line.Substring(0, $eqIdx).Trim()
            $v = $line.Substring($eqIdx + 1).Trim()
            if (($v.StartsWith('"') -and $v.EndsWith('"')) -or ($v.StartsWith("'") -and $v.EndsWith("'"))) {
                if ($v.Length -ge 2) { $v = $v.Substring(1, $v.Length - 2) }
            }
            $map[$k] = $v
        }
    }
    return $map
}

function Invoke-PsqlFileInContainer([string]$SqlPath, [string]$PgUser, [string]$PgDb) {
    $sqlText = ([System.IO.File]::ReadAllText($SqlPath, $utf8NoBom)) -replace "`r`n", "`n"
    $sqlText | & docker compose --env-file $EnvFile -f $ComposeFile exec -T postgres psql -v ON_ERROR_STOP=1 -U $PgUser -d $PgDb
}

$TotalSw = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location $RootDir
try {
    $titleText = if ($infraOnlyFlag) { 'Rhenium 开发级 Docker 基础设施一键启动（--infra-only，Windows 11）' } else { 'Rhenium 开发级 Docker 全栈一键启动（8 服务，Windows 11）' }
    Write-Host ("{0}{1}{2}{3}" -f $BOLD, $CYAN, $titleText, $RESET)
    Write-Host ("  {0}编排文件:{1} {2}" -f $DIM, $RESET, $ComposeFile)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)

    $dockerOk = Invoke-Step '检查 Docker 环境' '确认 docker CLI、Compose v2 与 Docker Desktop 守护进程可用。' {
        if (-not (Get-Command docker -ErrorAction SilentlyContinue)) {
            throw '未找到 docker 命令，请先安装 Docker Desktop。'
        }
        & docker compose version | Out-Null
        if ($LASTEXITCODE -ne 0) { return }
        & docker info | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Host '  提示：Docker Desktop 尚未启动，请先打开 Docker Desktop 后重试。'
            return
        }
        Write-Host '  ✓ Docker 与 Compose v2 就绪'
    }

    $envOk = Invoke-Step '准备本地 .env 配置' '缺失时从 .env.example 复制，已有 .env 不会被覆盖。' {
        if (-not (Test-Path $EnvFile)) {
            Copy-Item $EnvExample $EnvFile
            Write-Host ("  ✓ 已从 .env.example 生成 {0}" -f $EnvFile)
        }
        else {
            Write-Host ("  ℹ 保留现有 .env：{0}" -f $EnvFile)
        }
    }

    $upOk = $false
    if ($dockerOk -and $envOk) {
        $upDesc = if ($infraOnlyFlag) {
            '启动 Postgres / Redis / RabbitMQ / go-judge 并等待健康检查通过。'
        } else {
            '构建并拉起 Nginx + 前端 + 两个后端 + Postgres/Redis/RabbitMQ/go-judge，并等待健康检查通过。'
        }
        $upOk = Invoke-Step '构建/拉起并等待开发容器就绪' $upDesc {
            if ($infraOnlyFlag) {
                & docker compose --env-file $EnvFile -f $ComposeFile up -d --wait
            }
            else {
                & docker compose --env-file $EnvFile -f $ComposeFile up -d --build --wait
            }
        }
    }
    else {
        Add-StepResult '构建/拉起并等待开发容器就绪' 'SKIP' 0 0
    }

    if ($skipDbFlag) {
        Add-StepResult '容器内幂等初始化数据库' 'SKIP' 0 0
    }
    elseif ($upOk) {
        $null = Invoke-Step '容器内幂等初始化数据库' '通过 postgres 容器内 psql 首次建表并重灌 RBAC/配置/语言种子（无需宿主机装 psql/sqlx）。' {
            $envMap = Read-DotEnvMap $EnvFile
            $pgUser = if ($envMap.ContainsKey('POSTGRES_USER')) { $envMap['POSTGRES_USER'] } else { 'rhenium' }
            $pgDb = if ($envMap.ContainsKey('POSTGRES_DB')) { $envMap['POSTGRES_DB'] } else { 'rhenium' }

            $existsRaw = & docker compose --env-file $EnvFile -f $ComposeFile exec -T postgres psql -v ON_ERROR_STOP=1 -U $pgUser -d $pgDb -tAc "SELECT to_regclass('public.user_account');"
            if ($LASTEXITCODE -ne 0) { return }
            $exists = (($existsRaw -join "`n").Trim())

            if ([string]::IsNullOrEmpty($exists)) {
                Write-Host '  -> 检测到空库，导入初始建表脚本 db\migrations\0001_init.sql ...'
                Invoke-PsqlFileInContainer $MigrationSql $pgUser $pgDb
                if ($LASTEXITCODE -ne 0) { return }
            }
            else {
                Write-Host '  ℹ 检测到表 user_account 已存在，跳过 0001_init.sql 建表（保留已有数据）。'
            }

            Write-Host '  -> 注入幂等初始化种子 db\seed\001_init_rbac_languages.sql ...'
            Invoke-PsqlFileInContainer $SeedSql $pgUser $pgDb
        }
    }
    else {
        Add-StepResult '容器内幂等初始化数据库' 'SKIP' 0 0
    }
}
finally {
    Pop-Location
}
$TotalSw.Stop()

$passed = 0; $failed = 0; $skipped = 0
Write-Host ""
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("{0}{1}开发基础设施启动汇总{2}" -f $BOLD, $CYAN, $RESET)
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
    [Console]::Error.WriteLine('  ✗ 基础设施启动未全部完成，请排查上方失败输出。')
    exit 1
}

$finalEnv = Read-DotEnvMap $EnvFile
$bindHost = if ($finalEnv.ContainsKey('DEV_BIND_HOST')) { $finalEnv['DEV_BIND_HOST'] } else { '127.0.0.1' }
$httpPort = if ($finalEnv.ContainsKey('DEV_HTTP_PORT')) { $finalEnv['DEV_HTTP_PORT'] } else { '80' }
$finalDb = if ($finalEnv.ContainsKey('POSTGRES_DB')) { $finalEnv['POSTGRES_DB'] } else { 'rhenium' }
$finalUser = if ($finalEnv.ContainsKey('POSTGRES_USER')) { $finalEnv['POSTGRES_USER'] } else { 'rhenium' }

if ($infraOnlyFlag) {
    Write-Host ("  {0}✓ 开发基础设施已就绪（默认绑定 {1}）：{2}" -f $GREEN, $bindHost, $RESET)
}
else {
    Write-Host ("  {0}✓ Rhenium 开发全栈 8 服务已就绪（默认绑定 {1}）：{2}" -f $GREEN, $bindHost, $RESET)
    $nginxUrl = if ($httpPort -eq '80') { "http://$bindHost" } else { "http://${bindHost}:$httpPort" }
    Write-Host ("    - Nginx 统一入口  : {0}  (/ -> 前端, /api -> 后端, /upload -> 共享卷)" -f $nginxUrl)
    Write-Host ("    - Frontend (Vite+): http://{0}:5173  (支持源码挂载热更新)" -f $bindHost)
    Write-Host ("    - rhenium-api     : http://{0}:8080/health  (OpenAPI: /api-docs/openapi.json)" -f $bindHost)
    Write-Host ("    - rhenium-judger  : http://{0}:8090/health" -f $bindHost)
}
Write-Host ("    - PostgreSQL 16   : {0}:5432  (db={1} user={2})" -f $bindHost, $finalDb, $finalUser)
Write-Host ("    - Redis 7         : {0}:6379" -f $bindHost)
Write-Host ("    - RabbitMQ 3.13   : AMQP {0}:5672 | 管理台 http://{0}:15672" -f $bindHost)
Write-Host ("    - go-judge        : http://{0}:5050  {1}(开发态 privileged: true，仅限本机联调){2}" -f $bindHost, $YELLOW, $RESET)
Write-Host ("  {0}提示：{1}停用容器请运行 .\scripts\infra-down.ps1；彻底清卷卸载请加 --purge。" -f $DIM, $RESET)
exit 0
