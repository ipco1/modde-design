# Windows: runs cargo inside a job object, so cargo and every process it starts (rustc, the linker, test binaries)
# share at most 4 CPUs and 7 GB of committed memory (owner, 2026-12-01). Override with FC_BUILD_CPUS / FC_BUILD_MEMORY_MB.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/cargo-limited.ps1 build --workspace
param([Parameter(ValueFromRemainingArguments = $true)][string[]]$CargoArgs)

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Job {
    [StructLayout(LayoutKind.Sequential)]
    struct BasicLimit {
        public long PerProcessUserTimeLimit; public long PerJobUserTimeLimit; public uint LimitFlags;
        public UIntPtr MinimumWorkingSetSize; public UIntPtr MaximumWorkingSetSize; public uint ActiveProcessLimit;
        public UIntPtr Affinity; public uint PriorityClass; public uint SchedulingClass;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct IoCounters { public ulong a, b, c, d, e, f; }
    [StructLayout(LayoutKind.Sequential)]
    struct ExtendedLimit {
        public BasicLimit Basic; public IoCounters Io; public UIntPtr ProcessMemoryLimit;
        public UIntPtr JobMemoryLimit; public UIntPtr PeakProcessMemoryUsed; public UIntPtr PeakJobMemoryUsed;
    }
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr CreateJobObject(IntPtr a, string n);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool SetInformationJobObject(IntPtr job, int cls, ref ExtendedLimit info, int size);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr job, IntPtr p);
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
    public static void LimitSelf(ulong memoryBytes, int cpus) {
        IntPtr job = CreateJobObject(IntPtr.Zero, null);
        var info = new ExtendedLimit();
        // JOB_MEMORY 0x200 | AFFINITY 0x10 | KILL_ON_JOB_CLOSE 0x2000
        info.Basic.LimitFlags = 0x200 | 0x10 | 0x2000;
        info.Basic.Affinity = new UIntPtr((1UL << cpus) - 1);
        info.JobMemoryLimit = new UIntPtr(memoryBytes);
        if (!SetInformationJobObject(job, 9, ref info, Marshal.SizeOf(info)))
            throw new Exception("SetInformationJobObject failed: " + Marshal.GetLastWin32Error());
        if (!AssignProcessToJobObject(job, GetCurrentProcess()))
            throw new Exception("AssignProcessToJobObject failed: " + Marshal.GetLastWin32Error());
    }
}
"@

# One build at a time across every checkout and worktree (owner, 2026-12-02): a machine-wide mutex, the twin of the
# lock in cargo-limited.sh. A build that died while holding it leaves it abandoned, which still counts as acquired.
$lock = New-Object System.Threading.Mutex($false, "Global\frankencanvas-cargo-build")
try {
    if (-not $lock.WaitOne(0)) {
        Write-Host "cargo-limited: another build is running; waiting for it to finish..."
        [void]$lock.WaitOne()
    }
} catch [System.Threading.AbandonedMutexException] { }

$mb = if ($env:FC_BUILD_MEMORY_MB) { [uint64]$env:FC_BUILD_MEMORY_MB } else { 7168 }
$cpus = if ($env:FC_BUILD_CPUS) { [int]$env:FC_BUILD_CPUS } else { 4 }
[Job]::LimitSelf($mb * 1MB, $cpus)
$env:CARGO_BUILD_JOBS = "$cpus"
$env:RUST_TEST_THREADS = "$cpus"
# The workspace crates keep line tables only (backtraces still name file and line): with full debug info fc-core's
# rlib is ~460 MB, and four rustc processes that each map it (the fc-mcp test binaries) run out of the 7 GB.
$config = @()
foreach ($crate in "fc-core", "fc-app", "fc-mcp", "fc-net", "fc-fonts", "fc-render") {
    $config += "--config"
    $config += "profile.dev.package.$crate.debug='line-tables-only'"
}
& cargo @config @CargoArgs
$code = $LASTEXITCODE
$lock.ReleaseMutex()
exit $code




