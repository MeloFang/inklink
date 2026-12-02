# 后台循环：网络一通就拉标点模型并解包（ASCII only，避免 PS 5.1 ANSI 乱码）
for ($i = 0; $i -lt 200; $i++) {
    try {
        $c = (Invoke-WebRequest -Uri 'https://github.com' -UseBasicParsing -TimeoutSec 10 -EA SilentlyContinue).StatusCode
        if ($c -eq 200) {
            $dst = 'C:\dsh\work\models\sherpa\punct.tar.bz2'
            Invoke-WebRequest -Uri 'https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-punct-ct-transformer-zh-en-vocab272727-2024-04-12.tar.bz2' -OutFile $dst -UseBasicParsing -TimeoutSec 180
            if ((Get-Item $dst).Length -gt 1MB) {
                tar -xjf $dst -C 'C:\dsh\work\models\sherpa\'
                $inner = Get-ChildItem 'C:\dsh\work\models\sherpa' -Directory | Where-Object Name -like 'sherpa-onnx-punct*'
                New-Item -ItemType Directory -Force 'C:\dsh\work\models\sherpa\punctuation' | Out-Null
                Copy-Item "$($inner.FullName)\*" 'C:\dsh\work\models\sherpa\punctuation\' -Force
                Write-Output "DONE: punctuation model ready"
                git -C C:\dsh\work\inklink push origin main 2>&1 | Select-Object -Last 1
                exit 0
            }
        }
    } catch { }
    Start-Sleep -Seconds 45
}
Write-Output "GIVEUP: no network in 200 rounds"
