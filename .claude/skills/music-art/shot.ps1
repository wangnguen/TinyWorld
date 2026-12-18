param([int]$X, [int]$Y, [int]$W, [int]$H, [string]$Out, [int]$Zoom = 3)
# Chụp vùng màn hình (pixel vật lý) ra PNG: bản 1:1 và bản phóng $Zoom lần (nearest) cạnh nhau.
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap $W, $H
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($X, $Y, 0, 0, (New-Object System.Drawing.Size $W, $H))
$sheet = New-Object System.Drawing.Bitmap ($W + 8 + $W * $Zoom), ($H * $Zoom)
$s = [System.Drawing.Graphics]::FromImage($sheet)
$s.Clear([System.Drawing.Color]::White)
$s.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
$s.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
$s.DrawImage($bmp, 0, 0, $W, $H)
$s.DrawImage($bmp, $W + 8, 0, $W * $Zoom, $H * $Zoom)
$sheet.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
"saved $Out"
