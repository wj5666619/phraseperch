# 用系统自带 Windows.Media.Ocr 识别图片文字（离线、无外部依赖）。
# 由 PhrasePerch 调起：powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File ocr.ps1 -Path <图片> [-Scale <倍数>]
# 输出：stdout 为识别到的纯文本（UTF-8，行间 \n）；无文字则输出空。
param(
    [Parameter(Mandatory = $true)][string]$Path,
    [double]$Scale = 0
)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

if (-not (Test-Path -LiteralPath $Path)) { exit 3 }

Add-Type -AssemblyName System.Runtime.WindowsRuntime | Out-Null
[Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime] | Out-Null
[Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime] | Out-Null
[Windows.Storage.FileAccessMode, Windows.Storage, ContentType = WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType = WindowsRuntime] | Out-Null
[Windows.Globalization.Language, Windows.Globalization, ContentType = WindowsRuntime] | Out-Null

$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
        $_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and
        $_.GetParameters()[0].ParameterType.Name -eq "IAsyncOperation``1"
    })[0]

function Await($op, $type) {
    $task = $asTaskGeneric.MakeGenericMethod($type).Invoke($null, @($op))
    $task.Wait(-1) | Out-Null
    $task.Result
}

# 引擎：优先简体中文，退回用户语言（纯英文图片也走这条）
$engine = $null
if ([Windows.Media.Ocr.OcrEngine]::IsLanguageSupported([Windows.Globalization.Language]::new("zh-Hans-CN"))) {
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new("zh-Hans-CN"))
}
if (-not $engine) { $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages() }
if (-not $engine) { [Console]::Error.WriteLine("no-ocr-engine"); exit 2 }

# 小图放大后识别率明显提升（小字号是最常见失败原因）；超宽图缩回 OCR 的 10000px 限内。
$target = $Path
$temp = $null
$tryResize = $true
try { Add-Type -AssemblyName System.Drawing | Out-Null } catch { $tryResize = $false }

if ($tryResize) {
    $src = $null
    try { $src = [System.Drawing.Image]::FromFile($Path) } catch { $src = $null }
    if ($src) {
        if ($Scale -le 0) {
            $long = [Math]::Max($src.Width, $src.Height)
            if ($long -le 1600) { $Scale = 2.0 }
            elseif ($long -gt 5000) { $Scale = 5000.0 / $long }
            else { $Scale = 1.0 }
        }
        if ([Math]::Abs($Scale - 1.0) -gt 0.01) {
            $w = [int][Math]::Round($src.Width * $Scale)
            $h = [int][Math]::Round($src.Height * $Scale)
            $w = [Math]::Max(1, [Math]::Min($w, 9990))
            $h = [Math]::Max(1, [Math]::Min($h, 9990))
            $bmp = New-Object System.Drawing.Bitmap($w, $h)
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.DrawImage($src, 0, 0, $w, $h)
            $g.Dispose()
            $temp = Join-Path $env:TEMP ("pp-ocr-" + [Guid]::NewGuid().ToString("N") + ".png")
            $bmp.Save($temp, [System.Drawing.Imaging.ImageFormat]::Png)
            $bmp.Dispose()
            $target = $temp
        }
        $src.Dispose()
    }
}

try {
    $file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($target)) ([Windows.Storage.StorageFile])
    $stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
    $decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
    $bitmap = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
    $result = Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
    $lines = @()
    foreach ($line in $result.Lines) {
        if ($line.Text) { $lines += $line.Text }
    }
    $stream.Dispose()
    [Console]::Out.Write(($lines -join "`n"))
}
finally {
    if ($temp -and (Test-Path -LiteralPath $temp)) { Remove-Item -LiteralPath $temp -ErrorAction SilentlyContinue }
}
