# Looks at the app's main window the way a person does: takes a picture of that
# part of the screen and says how much there is to see. A window that has gone
# white or black has next to no colours.
#
#   ./tools/look-at-window.ps1 -Id <process id> -Out <picture.png>
#
# Prints one line of JSON: windows, colours, title, front (whether it has the focus).
param([int]$Id, [string]$Out)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Look {
  public struct Rect { public int Left, Top, Right, Bottom; }
  delegate bool Each(IntPtr window, IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr data);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static string Title(IntPtr window) { var text = new StringBuilder(200); GetWindowText(window, text, 200); return text.ToString(); }
  public static List<IntPtr> Of(int id) {
    var found = new List<IntPtr>();
    EnumWindows((window, data) => { uint process; GetWindowThreadProcessId(window, out process); if (process == id && IsWindowVisible(window) && Title(window).StartsWith("Nuclear Thunder Live")) found.Add(window); return true; }, IntPtr.Zero);
    return found;
  }
}
"@
[Look]::SetProcessDPIAware() | Out-Null
$windows = @([Look]::Of($Id))
$main = @($windows | Where-Object { [Look]::Title($_) -eq "Nuclear Thunder Live" })
$answer = [ordered]@{ windows = @($windows | ForEach-Object { [Look]::Title($_) }); mains = $main.Count; colours = 0; front = $false }
if ($main.Count) {
  $rect = New-Object Look+Rect
  [Look]::GetWindowRect($main[0], [ref]$rect) | Out-Null
  $answer.front = [Look]::GetForegroundWindow() -eq $main[0]
  $answer.place = "$($rect.Left),$($rect.Top) $($rect.Right - $rect.Left)x$($rect.Bottom - $rect.Top)"
  $picture = New-Object System.Drawing.Bitmap ($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top)
  $pen = [System.Drawing.Graphics]::FromImage($picture)
  $pen.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $picture.Size)
  $seen = New-Object 'System.Collections.Generic.HashSet[int]'
  # the lower part only: the title bar and the buttons would be there anyway
  for ($x = 20; $x -lt [Math]::Min($picture.Width, 1000); $x += 9) { for ($y = 140; $y -lt [Math]::Min($picture.Height, 700); $y += 9) { [void]$seen.Add($picture.GetPixel($x, $y).ToArgb()) } }
  $answer.colours = $seen.Count
  if ($Out) { $picture.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png) }
  $pen.Dispose(); $picture.Dispose()
}
$answer | ConvertTo-Json -Compress
