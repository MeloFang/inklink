# 后台循环：任意一个源通就拉标点模型 + 推送积压提交（ASCII only）
$urls = @(
    'https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-punct-ct-transformer-zh-en-vocab272727-2024-04-12.tar.bz2',
    'https://hf-mirror.com/csukuangfj/sherpa-onnx-punct-ct-transformer-zh-en-vocab272727-2024-04-12/resolve/main/model.onnx'
)
for ($i = 0; $i -lt 400; $i++) {
    foreach ($u in $urls) {
        try {
            $dst = 'C:\dsh\work\models\sherpa\punct.tar.bz2'
            Invoke-WebRequest -Uri $u -OutFile $dst -UseBasicParsing -TimeoutSec 120
            if ((Test-Path $dst) -and (Get-Item $dst).Length -gt 500KB) {
                if ($dst -like '*.tar.bz2') {
                    tar -xjf $dst -C 'C:\dsh\work\models\sherpa\'
                    $inner = Get-ChildItem 'C:\dsh\work\models\sherpa' -Directory | Where-Object Name -like 'sherpa-onnx-punct*'
                    New-Item -ItemType Directory -Force 'C:\dsh\work\models\sherpa\punctuation' | Out-Null
                    Copy-Item "$($inner.FullName)\*" 'C:\dsh\work\models\sherpa\punctuation\' -Force
                }
                Write-Output "DONE: punct model ready"
                git -C C:\\dsh\\work\\inklink push origin main 2>&1 | Select-Object -Last 1
                exit 0
            }
        } catch { }
    }
    # 每轮顺手试一次推送
    git -C C:\\dsh\\work\\inklink push origin main 2>&1 | Out-Null
    Start-Sleep -Seconds 60
}
Write-Output "GIVEUP"
