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
Rhenium 前后端契约同步脚本（Windows 11 / PowerShell，会覆盖写入工作区契约文件）

用法：
  .\scripts\sync-contracts.ps1 [--help]

执行步骤（共 3 步汇总）：
  [1/3] 从 rhenium-api 导出 OpenAPI 3.1 文档 -> contracts\openapi.json
  [2/3] 从 Rust Crate 导出 ts-rs 类型定义     -> contracts\ts\
  [3/3] 生成并格式化前端 TypeScript API 类型 -> frontend\src\api\generated\schema.d.ts

提示：
  - 本脚本会直接改写工作区内的生成文件，仅在有意变更接口契约时执行。
  - 只读校验请运行 .\scripts\verify-contracts.ps1。

环境变量与退出码：
  NO_COLOR=1   关闭终端 ANSI 颜色（重定向输出时自动关闭）
  退出码       0 = 同步成功 | 1 = 生成失败或缺少 pnpm | 2 = 参数错误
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
$BackendManifest = Join-Path (Join-Path $RootDir 'backend') 'Cargo.toml'
$ContractsDir = Join-Path $RootDir 'contracts'
$ContractsTsDir = Join-Path $ContractsDir 'ts'
$OpenApiOut = Join-Path $ContractsDir 'openapi.json'
$FrontendDir = Join-Path $RootDir 'frontend'
$FrontendBinDir = Join-Path (Join-Path $FrontendDir 'node_modules') '.bin'
$GeneratedDir = Join-Path (Join-Path (Join-Path $FrontendDir 'src') 'api') 'generated'

foreach ($candBin in @(
    (Join-Path $env:USERPROFILE '.cargo\bin'),
    (Join-Path $env:LOCALAPPDATA 'pnpm'),
    (Join-Path $env:APPDATA 'npm')
)) {
    if ($candBin -and (Test-Path $candBin) -and ($env:Path -split ';' -notcontains $candBin)) {
        $env:Path = "$candBin;$env:Path"
    }
}

function Test-DockerReady {
    if (-not (Get-Command docker -ErrorAction SilentlyContinue)) { return $false }
    & docker info | Out-Null
    return ($LASTEXITCODE -eq 0)
}

function Ensure-RustBuilderImage {
    $dockerfile = Join-Path (Join-Path (Join-Path $RootDir 'deploy') 'docker') 'Dockerfile.api'
    & docker build --target builder -f $dockerfile -t rhenium-rust-builder:dev $RootDir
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

function Invoke-Step([string]$Name, [string]$Description, [string]$CmdPreview, [scriptblock]$Action) {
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

$TotalSw = [System.Diagnostics.Stopwatch]::StartNew()
Push-Location $RootDir
try {
    New-Item -ItemType Directory -Force -Path $ContractsTsDir | Out-Null
    New-Item -ItemType Directory -Force -Path $GeneratedDir | Out-Null

    Write-Host ("{0}{1}Rhenium 前后端契约同步（写入模式 · Windows 11）{2}" -f $BOLD, $CYAN, $RESET)
    Write-Host ("  {0}仓库根目录:{1} {2}" -f $DIM, $RESET, $RootDir)
    Write-Host ("  {0}模式提示:{1}   {2}本脚本会原地更新 contracts\ 与 frontend\src\api\generated\（只读校验请用 verify-contracts.ps1）{3}" -f $DIM, $RESET, $YELLOW, $RESET)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)

    $openApiOk = Invoke-Step `
        '导出 OpenAPI 3.1 文档 (contracts\openapi.json)' `
        '运行 rhenium-api 的 gen_openapi 工具更新 contracts\openapi.json。' `
        'cargo run --locked --manifest-path backend/Cargo.toml -p rhenium-api --bin gen_openapi -- --out contracts/openapi.json' {
        if (Get-Command cargo -ErrorAction SilentlyContinue) {
            & cargo run --locked --manifest-path $BackendManifest -p rhenium-api --bin gen_openapi -- --out $OpenApiOut
        }
        elseif (Test-DockerReady) {
            Write-Host '  ℹ 宿主机未安装 cargo，自动切换至 Docker builder 容器导出 OpenAPI ...'
            Ensure-RustBuilderImage
            if ($LASTEXITCODE -ne 0) { return }
            & docker run --rm -v "${ContractsDir}:/out" rhenium-rust-builder:dev cargo run --locked --manifest-path /app/backend/Cargo.toml -p rhenium-api --bin gen_openapi -- --out /out/openapi.json
        }
        else {
            $global:LASTEXITCODE = 127
            throw '未找到 cargo（%USERPROFILE%\.cargo\bin 也无可执行文件），且 Docker 不可用。'
        }
    }

    $null = Invoke-Step `
        '导出 ts-rs 类型绑定 (contracts\ts\)' `
        '将导出目录设为 contracts\ts，运行各后端 Crate 的 export_bindings 单元测试。' `
        '$env:TS_RS_EXPORT_DIR="contracts\ts"; cargo test --locked --manifest-path backend/Cargo.toml -p ... export_bindings' {
        if (Get-Command cargo -ErrorAction SilentlyContinue) {
            $prevTsRs = $env:TS_RS_EXPORT_DIR
            $env:TS_RS_EXPORT_DIR = $ContractsTsDir
            try {
                & cargo test --locked --manifest-path $BackendManifest `
                    -p rhenium-core -p rhenium-auth -p rhenium-user -p rhenium-problem -p rhenium-contest -p rhenium-submission `
                    export_bindings
            }
            finally {
                if ($null -eq $prevTsRs) { Remove-Item Env:TS_RS_EXPORT_DIR -ErrorAction SilentlyContinue }
                else { $env:TS_RS_EXPORT_DIR = $prevTsRs }
            }
        }
        elseif (Test-DockerReady) {
            Write-Host '  ℹ 宿主机未安装 cargo，自动切换至 Docker builder 容器导出 ts-rs ...'
            Ensure-RustBuilderImage
            if ($LASTEXITCODE -ne 0) { return }
            & docker run --rm -e TS_RS_EXPORT_DIR=/out -v "${ContractsTsDir}:/out" rhenium-rust-builder:dev cargo test --locked --manifest-path /app/backend/Cargo.toml -p rhenium-core -p rhenium-auth -p rhenium-user -p rhenium-problem -p rhenium-contest -p rhenium-submission export_bindings
        }
        else {
            $global:LASTEXITCODE = 127
            throw '未找到 cargo，且 Docker 不可用。'
        }
    }

    if ($openApiOk) {
        $null = Invoke-Step `
            '生成前端强类型 API Schema (schema.d.ts)' `
            '基于 openapi.json 生成并格式化 schema.d.ts（优先使用本地 frontend\node_modules\.bin）。' `
            '(cd frontend; openapi-typescript / pnpm run gen:api)' {
            $oaBin = $null
            $vpBin = $null
            foreach ($c in @('openapi-typescript.cmd', 'openapi-typescript.exe', 'openapi-typescript')) {
                $p = Join-Path $FrontendBinDir $c
                if (Test-Path $p) { $oaBin = $p; break }
            }
            foreach ($c in @('vp.cmd', 'vp.exe', 'vp')) {
                $p = Join-Path $FrontendBinDir $c
                if (Test-Path $p) { $vpBin = $p; break }
            }
            if ($oaBin -and $vpBin) {
                Push-Location $FrontendDir
                try {
                    & $oaBin '..\contracts\openapi.json' '-o' 'src\api\generated\schema.d.ts'
                    if ($LASTEXITCODE -ne 0) { return }
                    & $vpBin 'fmt' 'src\api\generated\schema.d.ts'
                }
                finally {
                    Pop-Location
                }
            }
            elseif (Get-Command pnpm -ErrorAction SilentlyContinue) {
                Push-Location $FrontendDir
                try {
                    & pnpm run gen:api
                }
                finally {
                    Pop-Location
                }
            }
            elseif (Test-DockerReady) {
                Write-Host '  ℹ 宿主机缺少 frontend\node_modules 或 pnpm，切换至 Docker frontend 容器生成 ...'
                $composeFile = Join-Path (Join-Path $RootDir 'deploy') 'compose.dev.yml'
                $envFile = Join-Path $RootDir '.env'
                & docker compose --env-file $envFile -f $composeFile run --rm --no-deps frontend pnpm run gen:api
            }
            else {
                $global:LASTEXITCODE = 1
                throw '缺少 frontend\node_modules\.bin 或 pnpm，且 Docker 不可用。'
            }
        }
    }
    else {
        Add-StepResult '生成前端强类型 API Schema (schema.d.ts)' 'SKIP' 0 0
    }
}
finally {
    Pop-Location
}
$TotalSw.Stop()

$passed = 0; $failed = 0; $skipped = 0
Write-Host ""
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("{0}{1}API 契约同步结果汇总{2}" -f $BOLD, $CYAN, $RESET)
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("  {0}步骤   状态  耗时  退出码   同步任务{1}" -f $DIM, $RESET)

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
    [Console]::Error.WriteLine("  ✗ 契约同步未完整通过，请查看上方失败步骤输出。")
    exit 1
}

Write-Host ("  {0}✓ 契约同步全部完成。{1}" -f $GREEN, $RESET)
Write-Host ("  {0}建议复核：{1}git diff contracts/ frontend/src/api/generated/ ; .\scripts\verify-contracts.ps1" -f $DIM, $RESET)
exit 0
