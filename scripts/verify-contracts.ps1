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
Rhenium 前后端契约一致性校验脚本（Windows 11 / PowerShell，只读不修改工作区）

用法：
  .\scripts\verify-contracts.ps1 [--help]

校验流程（共 6 项汇总）：
  1. 导出临时 OpenAPI 3.1 文档
  2. 导出临时 ts-rs 类型绑定
  3. 生成并格式化临时前端 schema.d.ts
  4. 比对 contracts\openapi.json
  5. 比对 contracts\ts\
  6. 比对 frontend\src\api\generated\schema.d.ts

前置要求：
  需已安装前端依赖（frontend\node_modules\.bin\openapi-typescript 与 vp）。

环境变量与退出码：
  NO_COLOR=1   关闭终端 ANSI 颜色（重定向输出时自动关闭）
  退出码       0 = 完全一致 | 1 = 存在契约漂移或生成失败 | 2 = 参数错误或缺少前端工具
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
$FrontendDir = Join-Path $RootDir 'frontend'
$FrontendBinDir = Join-Path (Join-Path $FrontendDir 'node_modules') '.bin'
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("rhenium-contracts-" + [Guid]::NewGuid().ToString('N'))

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

$TotalSteps = 6
$Rule = ('─' * 72)
$Steps = New-Object System.Collections.Generic.List[object]

function Format-Duration([double]$Seconds) {
    $s = [int][Math]::Floor($Seconds)
    if ($s -ge 60) {
        return ('{0}m{1:00}s' -f [int][Math]::Floor($s / 60), ($s % 60))
    }
    return ('{0}s' -f $s)
}

function Resolve-NodeBin([string]$BinName) {
    foreach ($candidate in @("$BinName.cmd", "$BinName.exe", $BinName)) {
        $p = Join-Path $FrontendBinDir $candidate
        if (Test-Path $p) {
            return $p
        }
    }
    [Console]::Error.WriteLine("  ✗ 缺少可执行文件：$(Join-Path $FrontendBinDir $BinName)")
    [Console]::Error.WriteLine('  提示：请先执行 cd frontend; pnpm install')
    exit 2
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

function Compare-NormalizedTextFile([string]$CommittedPath, [string]$GeneratedPath, [string]$DisplayLabel) {
    if (-not (Test-Path $CommittedPath)) {
        Write-Host ("  {0}✗ 缺失已提交文件：{1}{2}" -f $RED, $DisplayLabel, $RESET)
        return $false
    }
    if (-not (Test-Path $GeneratedPath)) {
        Write-Host ("  {0}✗ 临时生成文件缺失：{1}{2}" -f $RED, $GeneratedPath, $RESET)
        return $false
    }
    $rawA = ([System.IO.File]::ReadAllText($CommittedPath, $utf8NoBom)) -replace "`r`n", "`n"
    $rawB = ([System.IO.File]::ReadAllText($GeneratedPath, $utf8NoBom)) -replace "`r`n", "`n"
    if ($rawA -ceq $rawB) {
        return $true
    }

    Write-Host ("  {0}✗ 内容不一致：{1}{2}" -f $RED, $DisplayLabel, $RESET)
    $linesA = $rawA -split "`n"
    $linesB = $rawB -split "`n"
    $max = [Math]::Max($linesA.Count, $linesB.Count)
    $shown = 0
    for ($i = 0; $i -lt $max -and $shown -lt 12; $i++) {
        $la = if ($i -lt $linesA.Count) { $linesA[$i] } else { '<EOF>' }
        $lb = if ($i -lt $linesB.Count) { $linesB[$i] } else { '<EOF>' }
        if ($la -cne $lb) {
            Write-Host ("    Line {0}:`n      - 已提交: {1}`n      + 新生成: {2}" -f ($i + 1), $la, $lb)
            $shown++
        }
    }
    return $false
}

function Compare-DirectoryContracts([string]$CommittedDir, [string]$GeneratedDir) {
    if (-not (Test-Path $CommittedDir)) {
        Write-Host ("  {0}✗ 缺失目录：{1}{2}" -f $RED, $CommittedDir, $RESET)
        return $false
    }
    $committedFiles = Get-ChildItem -Path $CommittedDir -Recurse -File | ForEach-Object {
        $_.FullName.Substring($CommittedDir.Length).TrimStart('\', '/') -replace '\\', '/'
    } | Sort-Object
    $generatedFiles = Get-ChildItem -Path $GeneratedDir -Recurse -File | ForEach-Object {
        $_.FullName.Substring($GeneratedDir.Length).TrimStart('\', '/') -replace '\\', '/'
    } | Sort-Object

    $ok = $true
    foreach ($f in $generatedFiles) {
        if ($committedFiles -notcontains $f) {
            Write-Host ("  {0}✗ 工作区缺失生成文件：contracts/ts/{1}{2}" -f $RED, $f, $RESET)
            $ok = $false
        }
    }
    foreach ($f in $committedFiles) {
        if ($generatedFiles -notcontains $f) {
            Write-Host ("  {0}✗ 工作区存在多余文件：contracts/ts/{1}{2}" -f $RED, $f, $RESET)
            $ok = $false
        }
    }
    foreach ($f in $committedFiles) {
        if ($generatedFiles -contains $f) {
            $relOs = $f -replace '/', [System.IO.Path]::DirectorySeparatorChar
            $matched = Compare-NormalizedTextFile (Join-Path $CommittedDir $relOs) (Join-Path $GeneratedDir $relOs) ("contracts/ts/$f")
            if (-not $matched) { $ok = $false }
        }
    }
    return $ok
}

$OpenApiTsBin = Resolve-NodeBin 'openapi-typescript'
$VpBin = Resolve-NodeBin 'vp'

$TotalSw = [System.Diagnostics.Stopwatch]::StartNew()
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null
try {
    $TmpOpenApi = Join-Path $TmpDir 'openapi.json'
    $TmpTsDir = Join-Path $TmpDir 'ts'
    $TmpSchema = Join-Path $TmpDir 'schema.d.ts'
    New-Item -ItemType Directory -Force -Path $TmpTsDir | Out-Null

    Write-Host ("{0}{1}Rhenium 前后端契约一致性校验（只读模式 · Windows 11）{2}" -f $BOLD, $CYAN, $RESET)
    Write-Host ("  {0}仓库根目录:{1}   {2}" -f $DIM, $RESET, $RootDir)
    Write-Host ("  {0}临时导出目录:{1} {2}（校验结束后自动清理）" -f $DIM, $RESET, $TmpDir)
    Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)

    $openApiOk = Invoke-Step '导出临时 OpenAPI 3.1 文档' '运行 gen_openapi 到临时文件，避免改动 contracts\openapi.json。' {
        if (Get-Command cargo -ErrorAction SilentlyContinue) {
            & cargo run --locked --manifest-path $BackendManifest -p rhenium-api --bin gen_openapi -- --out $TmpOpenApi
        }
        elseif (Test-DockerReady) {
            Write-Host '  ℹ 宿主机未安装 cargo，自动切换至 Docker builder 容器导出临时 OpenAPI ...'
            Ensure-RustBuilderImage
            if ($LASTEXITCODE -ne 0) { return }
            & docker run --rm -v "${TmpDir}:/out" rhenium-rust-builder:dev cargo run --locked --manifest-path /app/backend/Cargo.toml -p rhenium-api --bin gen_openapi -- --out /out/openapi.json
        }
        else {
            $global:LASTEXITCODE = 127
            throw '未找到 cargo（%USERPROFILE%\.cargo\bin 也无可执行文件），且 Docker 不可用。'
        }
    }

    $tsRsOk = Invoke-Step '导出临时 ts-rs 类型绑定' '通过 TS_RS_EXPORT_DIR 重定向导出路径至临时目录。' {
        if (Get-Command cargo -ErrorAction SilentlyContinue) {
            $prevTsRs = $env:TS_RS_EXPORT_DIR
            $env:TS_RS_EXPORT_DIR = $TmpTsDir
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
            Write-Host '  ℹ 宿主机未安装 cargo，自动切换至 Docker builder 容器导出临时 ts-rs ...'
            Ensure-RustBuilderImage
            if ($LASTEXITCODE -ne 0) { return }
            & docker run --rm -e TS_RS_EXPORT_DIR=/out -v "${TmpTsDir}:/out" rhenium-rust-builder:dev cargo test --locked --manifest-path /app/backend/Cargo.toml -p rhenium-core -p rhenium-auth -p rhenium-user -p rhenium-problem -p rhenium-contest -p rhenium-submission export_bindings
        }
        else {
            $global:LASTEXITCODE = 127
            throw '未找到 cargo，且 Docker 不可用。'
        }
    }

    $schemaOk = $false
    if ($openApiOk) {
        $schemaOk = Invoke-Step '生成并格式化临时 schema.d.ts' '在临时目录执行 openapi-typescript 与 vp fmt，保持项目格式化规则一致。' {
            & $OpenApiTsBin $TmpOpenApi -o $TmpSchema
            if ($LASTEXITCODE -ne 0) { return }
            Push-Location $FrontendDir
            try {
                & $VpBin fmt $TmpSchema
            }
            finally {
                Pop-Location
            }
        }
    }
    else {
        Add-StepResult '生成并格式化临时 schema.d.ts' 'SKIP' 0 0
    }

    $CommittedOpenApi = Join-Path (Join-Path $RootDir 'contracts') 'openapi.json'
    $CommittedTsDir = Join-Path (Join-Path $RootDir 'contracts') 'ts'
    $CommittedSchema = Join-Path (Join-Path (Join-Path (Join-Path $FrontendDir 'src') 'api') 'generated') 'schema.d.ts'

    if ($openApiOk) {
        $null = Invoke-Step '比对 contracts\openapi.json' '检查 OpenAPI 3.1 文档是否与后端完全一致。' {
            if (-not (Compare-NormalizedTextFile $CommittedOpenApi $TmpOpenApi 'contracts/openapi.json')) {
                $global:LASTEXITCODE = 1
            }
        }
    }
    else {
        Add-StepResult '比对 contracts\openapi.json' 'SKIP' 0 0
    }

    if ($tsRsOk) {
        $null = Invoke-Step '比对 contracts\ts\' '检测 ts-rs 绑定文件的修改、缺失或多余未追踪文件。' {
            if (-not (Compare-DirectoryContracts $CommittedTsDir $TmpTsDir)) {
                $global:LASTEXITCODE = 1
            }
        }
    }
    else {
        Add-StepResult '比对 contracts\ts\' 'SKIP' 0 0
    }

    if ($schemaOk) {
        $null = Invoke-Step '比对 frontend\src\api\generated\schema.d.ts' '检查前端生成的 OpenAPI TS 类型是否一致。' {
            if (-not (Compare-NormalizedTextFile $CommittedSchema $TmpSchema 'frontend/src/api/generated/schema.d.ts')) {
                $global:LASTEXITCODE = 1
            }
        }
    }
    else {
        Add-StepResult '比对 frontend\src\api\generated\schema.d.ts' 'SKIP' 0 0
    }
}
finally {
    if (Test-Path $TmpDir) {
        Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
    }
}
$TotalSw.Stop()

$passed = 0; $failed = 0; $skipped = 0
Write-Host ""
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("{0}{1}契约只读校验结果汇总{2}" -f $BOLD, $CYAN, $RESET)
Write-Host ("{0}{1}{2}" -f $DIM, $Rule, $RESET)
Write-Host ("  {0}步骤   状态  耗时  退出码   校验项{1}" -f $DIM, $RESET)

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
    [Console]::Error.WriteLine('  ✗ 校验未通过：前后端契约存在漂移或导出失败（工作区文件未被改写）。')
    [Console]::Error.WriteLine('  提示：若本次是有意修改接口或类型，请运行 .\scripts\sync-contracts.ps1 并检查 git diff。')
    exit 1
}

Write-Host ("  {0}✓ 校验通过：契约全部一致，未改写任何工作区文件。{1}" -f $GREEN, $RESET)
exit 0
