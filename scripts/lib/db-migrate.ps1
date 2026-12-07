function Invoke-RheniumPsqlQuery([string]$Query, [string]$EnvPath, [string]$ComposePath, [string]$User, [string]$Database) {
    $dockerArgs = @('compose', '--env-file', $EnvPath, '-f', $ComposePath, 'exec', '-T', 'postgres', 'psql', '-v', 'ON_ERROR_STOP=1', '-U', $User, '-d', $Database, '-tA')
    $output = $Query | & docker @dockerArgs
    if ($LASTEXITCODE -ne 0) { throw "psql query failed with exit code $LASTEXITCODE" }
    return (($output -join "`n").Trim())
}

function Invoke-RheniumMigrationFile([string]$SqlPath, [long]$Version, [string]$FileName, [string]$EnvPath, [string]$ComposePath, [string]$User, [string]$Database) {
    $sql = [System.IO.File]::ReadAllText($SqlPath, [System.Text.Encoding]::UTF8)
    $batch = $sql + "`nINSERT INTO public.schema_migrations(version, filename) VALUES ($Version, '$FileName');`n"
    $dockerArgs = @('compose', '--env-file', $EnvPath, '-f', $ComposePath, 'exec', '-T', 'postgres', 'psql', '-v', 'ON_ERROR_STOP=1', '-1', '-U', $User, '-d', $Database)
    $batch | & docker @dockerArgs
    if ($LASTEXITCODE -ne 0) { throw "Migration $FileName failed with exit code $LASTEXITCODE" }
}

function Invoke-RheniumDbMigrations([string]$MigrationDir, [string]$EnvPath, [string]$ComposePath, [string]$User, [string]$Database) {
    $null = Invoke-RheniumPsqlQuery 'CREATE TABLE IF NOT EXISTS public.schema_migrations (version BIGINT PRIMARY KEY, filename TEXT NOT NULL, applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW());' $EnvPath $ComposePath $User $Database
    $count = [int](Invoke-RheniumPsqlQuery 'SELECT COUNT(*) FROM public.schema_migrations;' $EnvPath $ComposePath $User $Database)
    if ($count -eq 0) {
        $state = Invoke-RheniumPsqlQuery "SELECT (SELECT COUNT(*) FROM unnest(ARRAY['user_account','role','problem','contest','submission','submission_case','user_statistics','system_config']) AS a(name) WHERE to_regclass('public.' || name) IS NOT NULL)::text || ':' || (SELECT COUNT(*) FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname='public' AND c.relkind IN ('r','p') AND c.relname <> 'schema_migrations')::text || ':' || COALESCE((SELECT format('%s:%s:%s', data_type, is_nullable, column_default) FROM information_schema.columns WHERE table_schema='public' AND table_name='submission' AND column_name='judge_version'), 'absent');" $EnvPath $ComposePath $User $Database
        $parts = $state.Split(':')
        if ($parts[1] -eq '0') { }
        elseif ($parts[0] -eq '8' -and ($parts[2] -eq 'absent' -or $parts[2] -in @('bigint:NO:1', 'bigint:NO:1::bigint'))) {
            $null = Invoke-RheniumPsqlQuery "INSERT INTO public.schema_migrations(version, filename) VALUES (1, '0001_init.sql');" $EnvPath $ComposePath $User $Database
        }
        else { throw "Refusing unknown or partial database (anchors=$($parts[0]), tables=$($parts[1]), judge_version=$($parts[2]))" }
    }
    $files = @(Get-ChildItem -LiteralPath $MigrationDir -File -Filter '*.sql' | Where-Object { $_.Name -match '^([0-9]+)_.+\.sql$' } | ForEach-Object {
        [pscustomobject]@{ Version = [long]$Matches[1]; File = $_ }
    } | Sort-Object Version)
    $seen = @{}
    foreach ($migration in $files) {
        if ($seen.ContainsKey($migration.Version)) { throw "Duplicate migration version $($migration.Version)" }
        $seen[$migration.Version] = $true
        $applied = Invoke-RheniumPsqlQuery "SELECT 1 FROM public.schema_migrations WHERE version=$($migration.Version);" $EnvPath $ComposePath $User $Database
        if ($applied -eq '1') { continue }
        Invoke-RheniumMigrationFile $migration.File.FullName $migration.Version $migration.File.Name $EnvPath $ComposePath $User $Database
    }
}
