"""Convert one extracted GTA V roof clip using its source and converted skeletons."""

import argparse
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent


def build_dictionary(spec, writer, inspector):
    data, _, _ = writer.compile_spec(spec, bits=16)
    data = bytearray(data)
    report = inspector.inspect_bytes(data)
    if not report["valid"]:
        raise ValueError(report["errors"])
    # VISE 0.9.1 counts from the start of the payload. Native sequences
    # measure TableEnd from the start of the 32-byte sequence header.
    for clip in report["clips"]:
        for anim in clip["anims"]:
            for block in anim["blocks"]:
                end = block["data_len"] + 32
                if block["stored_len"] not in (end, end - 32):
                    raise ValueError("Unexpected sequence layout")
                struct.pack_into("<I", data, 16 + block["offset"] + 16, end)
    report = inspector.inspect_bytes(data)
    if not report["valid"]:
        raise ValueError(report["errors"])
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ycd", type=Path)
    parser.add_argument("yft", type=Path)
    parser.add_argument("zft", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--clip", default="roof")
    parser.add_argument("--vise", type=Path, default=HERE.parents[1] / "work/vise-sdk")
    args = parser.parse_args()
    sys.path.insert(0, str(args.vise / "scripts/stream-anim"))
    import zcd_inspect
    import zcd_write

    subprocess.run(["dotnet", "build", HERE / "Roof.csproj", "--disable-build-servers",
                    "-p:NuGetAudit=false", "-v:q"], check=True)
    args.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.out) as tmp:
        command = ["dotnet", HERE / "bin/Debug/net10.0/Roof.dll",
                   args.ycd, args.yft, args.zft, args.clip, tmp]
        # Sample to a new directory so a stale output can never pass verification.
        subprocess.run(command, check=True)
        # The streamed filename and the dictionary inside it must match.
        dictionary = "va_" + args.zft.stem
        spec = Path(tmp) / (dictionary + ".vanim.json")
        zcd = dictionary + ".zcd"
        binary = Path(tmp) / zcd
        binary.write_bytes(build_dictionary(json.loads(spec.read_text(encoding="utf-8")),
                                            zcd_write, zcd_inspect))
        subprocess.run(command, check=True)
        shutil.copyfile(spec, args.out / spec.name)
        binary.replace(args.out / zcd)
        print(args.out / zcd)


if __name__ == "__main__":
    main()
