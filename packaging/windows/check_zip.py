"""Checks that the ZIP has exactly these files, and nothing from the tests: check_zip.py <zip>"""

import struct
import sys
import zipfile

PROGRAMS = {"ShellWiz.exe", "FileWiz.exe", "KeyWiz.exe", "ShellWizSetup.exe"}
NOTICES = {
    "CoreWiz-LICENSE.txt", "FileWiz-NOTICE.txt", "emojis-LICENSE.txt", "Inter-LICENSE.txt", "KeyWiz-NOTICE.txt", "dependency-versions.txt",
    "egui-Hack-Regular.txt", "egui-OFL.txt", "egui-UFL.txt", "egui-emoji-icon-font-mit-license.txt",
    "icon-licenses.txt", "shellwiz.svg", "wiz-ui-NOTICE.txt",
}
FILES = PROGRAMS | {"LICENSE", "NOTICE", "README.md"} | {f"notices/{name}" for name in NOTICES}


def windows_x64(data):
    if data[:2] != b"MZ" or len(data) < 64:
        return False
    start, = struct.unpack_from("<I", data, 60)
    return data[start:start + 6] == b"PE\0\0\x64\x86"


def problems(path):
    with zipfile.ZipFile(path) as archive:
        names = [info.filename for info in archive.infolist() if info.filename != "notices/" or info.file_size]
        wrong = [f"{name} is missing" for name in sorted(FILES - set(names))]
        wrong += [f"{name} does not belong here" for name in sorted(set(names) - FILES)]
        wrong += [f"{name} is there twice" for name in sorted({name for name in names if names.count(name) > 1})]
        for name in sorted(FILES & set(names)):
            data = archive.read(name)
            if not data:
                wrong.append(f"{name} is empty")
            elif name in PROGRAMS and not windows_x64(data):
                wrong.append(f"{name} is not a program for Windows x64")
    return wrong


if __name__ == "__main__":
    if found := problems(sys.argv[1]):
        sys.exit("\n".join(found))
    print(f"The ZIP has the right {len(FILES)} files.")
