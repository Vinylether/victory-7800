param([Parameter(Mandatory)][string]$SourceRoot)
$ErrorActionPreference = 'Stop'
# vkd3d-proton 0959f0e49d67d28d02f3dcc529435dfbeefb5d1c.
# Its memory.c is LGPL-2.1-or-later; the upstream copyright is preserved.
$source = Join-Path (Resolve-Path -LiteralPath $SourceRoot).Path 'libs\vkd3d\memory.c'
$beforeHash = '28D889EE578C6F88CF6091B9DD3110F92DF0C6625003399391C8A29CB9709062'
$afterHash = '83875158C49C403641E16971D1242857B7077CBE6D5B8C836330341FECA0F762'
$hash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
if ($hash -eq $afterHash) { Write-Output 'Budget lock fix already applied'; return }
if ($hash -ne $beforeHash) { throw 'Unexpected memory.c; use the documented upstream revision' }
$old = '        if (!rebar_budget || !respect_budget)'
$new = @'
        /* Failed candidates release the budget lock before trying another
         * type. Only a successful budgeted allocation still owns it here. */
        if (!rebar_budget || !respect_budget || vr != VK_SUCCESS)
'@
$text = [IO.File]::ReadAllText($source)
if (($text.Split([string[]]@($old), [StringSplitOptions]::None)).Count -ne 2) {
    throw 'Expected exactly one budget-lock cleanup condition'
}
$updated = $text.Replace($old, $new.Replace("`r`n", "`n"))
[IO.File]::WriteAllText($source, $updated, [Text.UTF8Encoding]::new($false))
if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $afterHash) {
    throw 'Patched source differs from the validated fix'
}
Write-Output 'Budget lock fix applied'
