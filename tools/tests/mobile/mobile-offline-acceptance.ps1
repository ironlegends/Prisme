# Run the token, page and QR suites with a temporary certificate. No Tailscale routes are used.
# Usage: pwsh tools/tests/mobile/mobile-offline-acceptance.ps1 [-VerifyInvitationExpiry]
# Requires Chrome, Playwright, OpenSSL from Git and Rust to build the lab program.
[CmdletBinding()]
param([switch]$VerifyInvitationExpiry)
$ErrorActionPreference='Stop'
if(Get-Process -Name 'prisme-mobile-native-lab' -ErrorAction SilentlyContinue){throw 'A native lab is already running; leave it alone.'}
$root=(Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$node=Join-Path $env:ProgramFiles 'nodejs\node.exe'
$ssl=Join-Path $env:ProgramFiles 'Git\usr\bin\openssl.exe'
$target=Join-Path $(if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{Join-Path $root 'target'}) 'native-mobile'
cargo build --locked --manifest-path (Join-Path $root 'tools/mobile-native-lab/Cargo.toml') --features mobile-token-lab --target-dir $target
if($LASTEXITCODE){throw 'The native lab does not build.'}
$native=Join-Path $target 'debug\prisme-mobile-native-lab.exe'
$settings=[ordered]@{
  PRISME_MOBILE_NATIVE_LAB_EXE=$native
  PRISME_MOBILE_LAB_PLAYWRIGHT=if($env:PRISME_MOBILE_LAB_PLAYWRIGHT){
    $env:PRISME_MOBILE_LAB_PLAYWRIGHT
  }else{Join-Path $env:APPDATA 'npm\node_modules\playwright\index.mjs'}
  PRISME_MOBILE_LAB_CHROME=(Join-Path $env:ProgramFiles 'Google\Chrome\Application\chrome.exe')
  PRISME_MOBILE_RUST_FIXTURE_EXE=$null
  PRISME_MOBILE_UI_EVIDENCE=$null
  PRISME_MOBILE_BROWSER_EXPIRY=$(if($VerifyInvitationExpiry){'1'}else{$null})
}
foreach($file in @($node,$ssl,$native,$settings.PRISME_MOBILE_LAB_PLAYWRIGHT,$settings.PRISME_MOBILE_LAB_CHROME)){
  if(!(Test-Path -LiteralPath $file -PathType Leaf)){throw 'A preinstalled QA dependency is missing; nothing was started.'}
}
$dir=Join-Path ([IO.Path]::GetTempPath()) ('PrismeOffline-'+[Guid]::NewGuid().ToString('N'))
$key=Join-Path $dir 'key.pem'; $cert=Join-Path $dir 'cert.pem'
$settings.PRISME_MOBILE_LAB_TLS_DIR=$dir
$old=@{}
foreach($name in $settings.Keys){$old[$name]=[Environment]::GetEnvironmentVariable($name,'Process')}
New-Item -ItemType Directory -Path $dir | Out-Null
Push-Location -LiteralPath $root
try{
  & $ssl req -x509 -newkey rsa:2048 -sha256 -nodes -days 1 -subj '/CN=prisme.wire-test.ts.net' -addext 'subjectAltName=DNS:prisme.wire-test.ts.net' -keyout $key -out $cert 2>$null
  if($LASTEXITCODE){throw 'Disposable local fixture certificate failed.'}
  foreach($name in $settings.Keys){[Environment]::SetEnvironmentVariable($name,$settings[$name],'Process')}
  & $node --test --test-concurrency=1 --test-reporter=tap mobile/contract/test.mjs mobile/pairing-fixture.test.mjs tools/tests/mobile/mobile-token-lab.test.mjs tools/tests/mobile/mobile-token-wire.test.mjs tools/tests/mobile/mobile-ui-loopback.test.mjs tools/tests/mobile/mobile-readonly-owner.test.mjs tools/tests/mobile/mobile-studio-qr.test.mjs | Tee-Object -Variable output
  if($LASTEXITCODE -or '# skipped 0' -notin $output){throw 'Offline acceptance failed or skipped cases.'}
}finally{
  foreach($name in $old.Keys){[Environment]::SetEnvironmentVariable($name,$old[$name],'Process')}
  Pop-Location
  foreach($path in @($key,$cert)){if(Test-Path -LiteralPath $path){Remove-Item -LiteralPath $path}}
  if(!(Get-ChildItem -LiteralPath $dir -Force)){Remove-Item -LiteralPath $dir}
  if((Test-Path -LiteralPath $dir) -or (Get-Process -Name 'prisme-mobile-native-lab' -ErrorAction SilentlyContinue)){
    throw 'Offline acceptance cleanup is incomplete.'
  }
  Write-Output 'Closed: no native lab process or temporary TLS material.'
}
