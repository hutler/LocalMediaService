# PowerShell 7, JDK 17, Android SDK 35. The keystore is supplied by the builder.
param(
    [Parameter(Mandatory)][string]$KeyStore,
    [string]$Alias = "localmediatv",
    [string]$Tools = "$env:ANDROID_HOME/build-tools/35.0.0",
    [string]$Platform = "$env:ANDROID_HOME/platforms/android-35/android.jar",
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
    Invoke-BuildTool "$Tools/aapt2.exe" @('compile','--dir',"$PSScriptRoot/res",'-o',"$work/res.zip")
    Invoke-BuildTool "$Tools/aapt2.exe" @('link','-I',$Platform,'--manifest',"$PSScriptRoot/AndroidManifest.xml",'--java',"$work/gen",'-o',"$work/app.apk","$work/res.zip")
    $sources = (Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*.java' -File).FullName
    Invoke-BuildTool "$bin/javac.exe" (@('--release','8','-encoding','UTF-8','-classpath',$Platform,'-d',"$work/classes","$work/gen/com/github/hutler/localmediatv/R.java") + $sources)
    Invoke-BuildTool "$bin/javac.exe" @('--release','8','-encoding','UTF-8','-classpath',"$work/classes",'-d',"$work/tests","$PSScriptRoot/../tests/UpdateSourceTest.java")
    Invoke-BuildTool "$bin/java.exe" @('-classpath',"$work/tests;$work/classes",'com.github.hutler.localmediatv.UpdateSourceTest')
    Invoke-BuildTool "$bin/jar.exe" @('cf',"$work/code.jar",'-C',"$work/classes",'.')
    Invoke-BuildTool "$bin/java.exe" @('-cp',"$Tools/lib/d8.jar",'com.android.tools.r8.D8','--release','--min-api','24','--lib',$Platform,'--output',$work,"$work/code.jar")
    Invoke-BuildTool "$bin/jar.exe" @('uf',"$work/app.apk",'-C',$work,'classes.dex')
    Invoke-BuildTool "$Tools/zipalign.exe" @('4',"$work/app.apk","$work/aligned.apk")
    Invoke-BuildTool "$bin/java.exe" @('-jar',"$Tools/lib/apksigner.jar",'sign','--ks',$KeyStore,'--ks-key-alias',$Alias,'--ks-pass','env:TV_STORE_PASS','--v4-signing-enabled','false','--out',"$work/signed.apk","$work/aligned.apk")
    Invoke-BuildTool "$bin/java.exe" @('-jar',"$Tools/lib/apksigner.jar",'verify','--verbose','--print-certs',"$work/signed.apk")
    Copy-Item -LiteralPath "$work/signed.apk" -Destination $Output
} finally {
    $folder = Get-Item -LiteralPath $work
    if ($folder.FullName -eq [IO.Path]::GetFullPath($work) -and !$folder.LinkType -and
        $folder.Parent.FullName -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath()) -and
        $folder.Name -match '^local-media-tv-[0-9a-f-]{36}$') {
        Remove-Item -LiteralPath $folder.FullName -Force -Recurse
    }
}
