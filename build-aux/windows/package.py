#!/usr/bin/env python3

import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile


def copy_file(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, destination)


def collect_dlls(prefix, modules, destination):
    dependencies = set()
    for module in modules:
        result = subprocess.run(
            ["ldd", module.as_posix()],
            capture_output=True,
            text=True,
            check=True,
        )
        for line in result.stdout.splitlines():
            if line.rstrip().endswith("=> not found"):
                raise RuntimeError(f"Missing dependency for {module}: {line.strip()}")
            match = re.search(r"=> /ucrt64/(.+\.dll) \(", line, re.IGNORECASE)
            if match:
                dependencies.add(prefix / match[1])
    for dll in sorted(dependencies):
        copy_file(dll, destination / dll.name)


def stage(stamp, source, prefix, name, app, schema, cli, *translations):
    stamp, source, prefix, app, schema = map(Path, (stamp, source, prefix, app, schema))
    cli = Path(cli) if cli != "-" else None
    icons = source / "crates/rnote-ui/data/icons"
    engine = source / "crates/rnote-engine/data"

    with tempfile.TemporaryDirectory(prefix="win-stage-", dir=stamp.parent) as work:
        runtime = Path(work) / "win-runtime"
        bin_dir = runtime / "bin"
        share = runtime / "share"

        pixbuf = prefix / "lib/gdk-pixbuf-2.0"
        loaders = sorted(pixbuf.glob("*/loaders/*.dll"))
        angle = sorted(prefix.glob("bin/libEGL*.dll")) + sorted(prefix.glob("bin/libGLES*.dll"))
        gdbus = prefix / "bin/gdbus.exe"
        programs = [app, gdbus] + ([cli] if cli else [])
        collect_dlls(prefix, [*programs, *loaders, *angle], bin_dir)
        openssl = [prefix / "bin" / dll for dll in ("libcrypto-4-x64.dll", "libssl-4-x64.dll")]
        for item in [*programs, *angle, *openssl]:
            copy_file(item, bin_dir / item.name)
        shutil.copytree(pixbuf, runtime / "lib/gdk-pixbuf-2.0")

        schemas = Path(work) / "schemas"
        copy_file(schema, schemas / schema.name)
        for item in (prefix / "share/glib-2.0/schemas").glob("org.gtk.*.xml"):
            copy_file(item, schemas / item.name)
        subprocess.run(["glib-compile-schemas", str(schemas)], check=True)
        copy_file(schemas / "gschemas.compiled", share / "glib-2.0/schemas/gschemas.compiled")

        for theme in ("hicolor", "Adwaita"):
            shutil.copytree(prefix / "share/icons" / theme, share / "icons" / theme)
        for icon in ("rnote.ico", "rnote-symbolic.ico", "application-rnote.ico"):
            copy_file(icons / icon, runtime / icon)
        app_id = schema.name.removesuffix(".gschema.xml")
        copy_file(icons / "scalable/apps/rnote.svg", share / "icons/hicolor/scalable/apps" / f"{app_id}.svg")

        for item in map(Path, translations):
            language = item.parent.parent.name
            locale = share / "locale" / language / "LC_MESSAGES"
            copy_file(item, locale / item.name)
            for catalog in ("glib20.mo", "gtk40.mo", "libadwaita.mo"):
                system_catalog = prefix / "share/locale" / language / "LC_MESSAGES" / catalog
                if system_catalog.is_file():
                    copy_file(system_catalog, locale / catalog)

        font_config = runtime / "etc/fonts"
        shutil.copytree(prefix / "etc/fonts", font_config)
        fonts_conf = font_config / "fonts.conf"
        config = fonts_conf.read_text(encoding="utf-8")
        config = re.sub(
            r"(?m)^[ \t]*<cachedir(?: [^>]+)?>[^<]*</cachedir>\n?",
            "",
            config,
        )
        config = config.replace(
            "</fontconfig>",
            f'  <cachedir prefix="xdg">{name}/fontconfig</cachedir>\n</fontconfig>',
        )
        fonts_conf.write_text(config, encoding="utf-8")
        (font_config / "conf.d" / f"00-{name}.conf").write_text(
            '<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">\n'
            f'<fontconfig><dir prefix="relative">../../../share/fonts/{name}</dir></fontconfig>\n',
            encoding="utf-8",
        )
        for font in [*sorted((engine / "fonts").glob("*.ttf")), engine / "fonts/LICENSES.md"]:
            copy_file(font, share / "fonts" / name / font.name)
        for sound in sorted((engine / "sounds").glob("*/*.wav")):
            copy_file(sound, share / name / "sounds" / sound.name)
        copy_file(engine / "sounds/LICENSES.md", share / name / "LICENSES.md")

        destination = stamp.parent / runtime.name
        if destination.exists():
            shutil.rmtree(destination)
        runtime.replace(destination)
        stamp.touch()


def installer(script):
    subprocess.run(["iscc", script], check=True)


def portable(output, runtime_stamp, launcher, display_name, license_file, readme):
    output = Path(output)
    runtime = Path(runtime_stamp).parent / "win-runtime"
    root = f"{display_name} Portable"
    with tempfile.TemporaryDirectory(prefix="win-zip-", dir=output.parent) as work:
        archive = Path(work) / output.name
        with ZipFile(archive, "w", compression=ZIP_DEFLATED, compresslevel=3) as zip_file:
            zip_file.write(launcher, f"{root}/{root}.exe")
            zip_file.write(license_file, f"{root}/LICENSE")
            zip_file.write(readme, f"{root}/使用说明.txt")
            for file in sorted(runtime.rglob("*")):
                if not file.is_file():
                    continue
                zip_file.write(file, f"{root}/app/{file.relative_to(runtime).as_posix()}")
        archive.replace(output)


if __name__ == "__main__":
    commands = {"stage": stage, "installer": installer, "portable": portable}
    commands[sys.argv[1]](*sys.argv[2:])
