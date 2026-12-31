"""What systemd and the kernel have really loaded, and what of it is another one now. It changes nothing.

It asks them and does not read their files, because somebody can load something and then put the old file back.
"""
from deploy import version
from security.run_program import ProgramError
from security.run_program import run_program

# What a unit may do, and what it starts. None of it changes by itself while the unit runs.
WORDS = (
    "LoadState", "UnitFileState", "FragmentPath", "DropInPaths", "NeedDaemonReload", "Type", "User", "Group",
    "SupplementaryGroups", "DynamicUser", "UMask", "WorkingDirectory", "RootDirectory", "RootImage", "Environment",
    "EnvironmentFiles", "PassEnvironment", "ExecCondition", "ExecStartPre", "ExecStart", "ExecStartPost", "ExecReload",
    "ExecStop", "ExecStopPost", "Restart", "Requires", "BindsTo", "PartOf", "OnFailure", "Slice", "Delegate",
    "ProtectSystem", "ProtectHome", "ProtectProc", "ProtectClock", "ProtectHostname", "ProtectKernelTunables",
    "ProtectKernelModules", "ProtectKernelLogs", "ProtectControlGroups", "PrivateTmp", "PrivateDevices",
    "PrivateNetwork", "PrivateUsers", "NoNewPrivileges", "CapabilityBoundingSet", "AmbientCapabilities",
    "RestrictNamespaces", "RestrictAddressFamilies", "RestrictSUIDSGID", "RestrictRealtime", "SystemCallFilter",
    "SystemCallArchitectures", "SystemCallErrorNumber", "MemoryDenyWriteExecute", "LockPersonality", "ReadWritePaths",
    "ReadOnlyPaths", "InaccessiblePaths", "ExecPaths", "NoExecPaths", "BindPaths", "BindReadOnlyPaths",
    "TemporaryFileSystem", "RuntimeDirectory", "StateDirectory", "IPAddressAllow", "IPAddressDeny", "SocketBindDeny",
    "MemoryMax", "TasksMax", "LimitNOFILE", "LimitCORE",
)

def _no_answer(path):
    return version.Wrong(f"{path.name} does not say what is loaded")

def _ask(path, *arguments):
    try:
        return run_program([str(path), *arguments], timeout=60, text=True, capture_output=True, check=True).stdout
    except (ProgramError, OSError, UnicodeError) as error:
        raise _no_answer(path) from error

def _unit(block):
    """Each name with its values. What systemd writes behind a command changes with each start, so it does not count. It
    begins with the last of these words, because an argument can have the same words in it."""
    values = {}
    for line in block.splitlines():
        name, _, value = line.partition("=")
        known = values.setdefault(name, [])
        if name.startswith("Exec"):
            known.append(value.rsplit(" ; start_time=", 1)[0])
        else:
            values[name] = sorted(known + value.split())
    return values

def _units(systemctl, units):
    text = _ask(systemctl, "show", "--property=" + ",".join(("Id", *WORDS)), *units)
    blocks = [_unit(block) for block in text.strip().split("\n\n")]
    answer = {" ".join(values.pop("Id", [])): values for values in blocks}
    if len(blocks) != len(answer) or answer.keys() != set(units):
        raise _no_answer(systemctl)
    if any(values.keys() - set(WORDS) for values in blocks):  # An argument with a line break in it.
        raise _no_answer(systemctl)
    return answer

def _tables(nft):
    tables = {}
    lines = []  # What stands before the first table does not count.
    for line in _ask(nft, "--stateless", "list", "ruleset").splitlines():
        if line.startswith("table "):
            lines = tables[line.removeprefix("table ").removesuffix(" {")] = []
        lines.append(line.strip())
    return tables

def read_loaded(systemctl, nft, units):
    return {"units": _units(systemctl, units), "tables": _tables(nft)}

def differences(was, now):
    for unit in sorted(was["units"].keys() | now["units"].keys()):
        before, after = was["units"].get(unit, {}), now["units"].get(unit, {})
        for name in sorted(before.keys() | after.keys()):
            if name != "NeedDaemonReload" and before.get(name) != after.get(name):
                yield f"systemd has loaded another {name} for {unit}"
        if after.get("NeedDaemonReload") == ["yes"]:
            yield f"systemd would load something else for {unit} now"
    for name in sorted(was["tables"].keys() | now["tables"].keys()):
        if name not in was["tables"]:
            yield f"the kernel has a new table {name}"
        elif name not in now["tables"]:
            yield f"the kernel has lost the table {name}"
        elif was["tables"][name] != now["tables"][name]:
            yield f"the kernel has other rules in the table {name}"
