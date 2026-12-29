$c = Add-Type -PassThru -Namespace W -Name C -MemberDefinition '[DllImport("advapi32", CharSet=CharSet.Unicode)] public static extern bool CredDeleteW(string n, int t, int f);'
cmdkey /list | Select-String 'target=(Mio\.Try .+)$' | ForEach-Object { [void]$c::CredDeleteW($_.Matches[0].Groups[1].Value.Trim(), 1, 0) }
