# Manual check in real applications. Start go-viet first and leave the mouse
# and keyboard alone: typing stops if another window takes focus.
# Uses new instances (Edge with a throwaway profile) and closes only those.
param([string[]]$Only = @('Edge', 'Excel', 'Word'))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$typer = Join-Path $PSScriptRoot '..\target\release\examples\type_keys.exe'
$shell = New-Object -ComObject WScript.Shell
$keys = 'diepej tieengs vieetj dduowcj'
$expected = -join ([char[]](0x64,0x69,0x1EC7,0x70,0x20,0x74,0x69,0x1EBF,0x6E,0x67,0x20,0x76,0x69,0x1EC7,0x74,0x20,0x111,0x1B0,0x1EE3,0x63))

function Show-Result($app, $actual) {
    $codes = ($actual.ToCharArray() | ForEach-Object { '{0:X}' -f [int]$_ }) -join ' '
    if ($actual -ceq $expected) { "ok   $app" } else { "FAIL ${app}: $actual [$codes]" }
}


function Send-Keys($program, $text, $window) {
    & $typer $program $text $window
    if ($LASTEXITCODE -ne 0) { throw "typing into $program was interrupted" }
    Start-Sleep -Milliseconds 500
}

function Test-Edge {
    $userData = Join-Path $env:TEMP ('goviet-edge-' + [guid]::NewGuid())
    $edge = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe').'(default)'
    $process = Start-Process $edge -PassThru -ArgumentList "--user-data-dir=`"$userData`"", '--no-first-run', '--force-renderer-accessibility', '--new-window', 'about:blank'
    try {
        Start-Sleep 5
        [void]$shell.AppActivate($process.Id)
        Start-Sleep -Milliseconds 500
        $shell.SendKeys('^l')
        Send-Keys 'msedge' $keys
        $value = [System.Windows.Automation.AutomationElement]::FocusedElement.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value
        Show-Result 'Edge address bar' $value
    } finally {
        taskkill /PID $process.Id /T /F | Out-Null
        Start-Sleep 1
        Remove-Item -Recurse -Force $userData -ErrorAction SilentlyContinue
    }
}

function Test-Excel {
    $excel = New-Object -ComObject Excel.Application
    try {
        $sheet = $excel.Workbooks.Add().ActiveSheet
        # Shares a prefix with the typed text, so Excel offers to complete it.
        $sheet.Range('A1').Value2 = 'dien thoai'
        $excel.Visible = $true
        $sheet.Range('A2').Select() | Out-Null
        Start-Sleep 1
        Send-Keys 'excel' $keys $excel.Hwnd
        $shell.SendKeys('{ENTER}')
        Start-Sleep 1
        Show-Result 'Excel with autocomplete' ([string]$sheet.Range('A2').Value2)
    } finally {
        $excel.DisplayAlerts = $false
        $excel.Quit()
    }
}

function Test-Word {
    $word = New-Object -ComObject Word.Application
    try {
        $document = $word.Documents.Add()
        $word.Visible = $true
        $word.Activate()
        Start-Sleep 1
        Send-Keys 'winword' $keys $word.ActiveWindow.Hwnd
        # Word capitalises the first letter of a sentence by itself.
        $text = $document.Content.Text.TrimEnd("`r")
        Show-Result 'Word' ($text.Substring(0, 1).ToLower() + $text.Substring(1))
    } finally {
        $document.Saved = $true
        $word.Quit([ref]0)
    }
}

foreach ($name in $Only) {
    $test = "Test-$name"
    try { & $test } catch { "SKIP ${test}: $($_.Exception.Message)" }
}
