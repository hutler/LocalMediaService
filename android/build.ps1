# PowerShell 7, JDK 17, Gradle 8.11.1, Android SDK 35. The keystore is supplied by the builder.
param(
    [Parameter(Mandatory)][string]$KeyStore,
    [string]$Alias = "localmediatv",
    [string]$Tools = "$env:ANDROID_HOME/build-tools/35.0.0",
    [string]$Gradle = "gradle.bat",
    [string]$Output = "$PSScriptRoot/LocalMediaTV.apk"
)
$ErrorActionPreference = 'Stop'
if (!$env:TV_STORE_PASS) { throw 'Set TV_STORE_PASS for the signing key and keystore.' }
function Invoke-BuildTool($Tool, [string[]]$Arguments) {
    & $Tool @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Tool failed" }
}
$work = Join-Path ([IO.Path]::GetTempPath()) ("local-media-tv-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
try {
    $bin = "$env:JAVA_HOME/bin"
    $src = "$PSScriptRoot/src/main/java"
    $pass = $env:TV_STORE_PASS
    try {
        Remove-Item Env:TV_STORE_PASS
        Invoke-BuildTool "$bin/javac.exe" @('--release','8','-encoding','UTF-8','-d',"$work/tests",
            "$src/Address.java","$src/Discovery.java","$src/Wake.java","$src/UpdateSource.java","$PSScriptRoot/../tests/UpdateSourceTest.java")
        Invoke-BuildTool "$bin/java.exe" @('-classpath',"$work/tests",'com.github.hutler.localmediatv.UpdateSourceTest')
        Invoke-BuildTool $Gradle @('-p',$PSScriptRoot,'--console=plain','--max-workers=4','assembleRelease')
    } finally {
        $env:TV_STORE_PASS = $pass
    }
    $unsigned = "$PSScriptRoot/build/outputs/apk/release/LocalMediaTV-release-unsigned.apk"
    if (!(Test-Path -LiteralPath $unsigned)) { throw 'Missing release APK' }
    Invoke-BuildTool "$bin/java.exe" @('-jar',"$Tools/lib/apksigner.jar",'sign','--ks',$KeyStore,'--ks-key-alias',$Alias,'--ks-pass','env:TV_STORE_PASS','--v4-signing-enabled','false','--out',"$work/signed.apk",$unsigned)
    Invoke-BuildTool "$bin/java.exe" @('-jar',"$Tools/lib/apksigner.jar",'verify','--verbose','--print-certs',"$work/signed.apk")
    if ((Get-Item "$work/signed.apk").Length -gt 8MB) { throw 'APK exceeds TV update limit' }
    Copy-Item -LiteralPath "$work/signed.apk" -Destination $Output
} finally {
    $folder = Get-Item -LiteralPath $work
    if ($folder.FullName -eq [IO.Path]::GetFullPath($work) -and !$folder.LinkType -and
        $folder.Parent.FullName -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath()) -and
        $folder.Name -match '^local-media-tv-[0-9a-f-]{36}$') {
        Remove-Item -LiteralPath $folder.FullName -Force -Recurse
    }
}
