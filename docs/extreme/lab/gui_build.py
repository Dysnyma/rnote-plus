"""An isolated copy of the GTK application with an internal synthetic workload."""

import os
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path
from latency import LAB, ROOT


def build(name, revision):
    tree = ROOT / ("gtk-" + name)
    tree.mkdir(exist_ok=True)
    commit = subprocess.check_output(
        ["git", "rev-parse", "--verify", revision + "^{commit}"], text=True
    ).strip()
    subprocess.run(
        ["git", "archive", "--format=zip", "-o", tree / "app.zip", commit], check=True
    )
    with zipfile.ZipFile(tree / "app.zip") as z:
        z.extractall(tree)
    (tree / "revision").write_text(commit)
    ui = tree / "crates/rnote-ui/src"
    shutil.copyfile("crates/rnote-ui/src/config.rs", ui / "config.rs")
    replay = (LAB / "gtk_replay.rs").read_text(encoding="utf-8")
    if (ui / "performance.rs").exists():
        replay = replay.replace(
            "// MONITOR_INPUT", "if on {canvas.trace_input(start,start,points);}"
        )
        replay = replay.replace(
            "// MONITOR_EXPORT", "crate::performance::dump(&canvas,&out);"
        )
        with (ui / "performance.rs").open("a") as f:
            f.write("""
pub(crate) fn dump(canvas:&RnCanvas,out:&std::path::Path){
    let t=canvas.imp().trace.borrow();
    let rows=t.as_ref().unwrap().rows.iter().copied().collect::<Vec<_>>();
    write_rows(&rows,std::io::BufWriter::new(std::fs::File::create_new(out.join("monitor.csv")).unwrap())).unwrap();
}
""")
    (ui / "gtk_replay.rs").write_text(replay, encoding="utf-8")
    with (ui / "main.rs").open("a") as f:
        f.write("\nmod gtk_replay;\n")
    app = ui / "appwindow/mod.rs"
    needle = "self.setup_action_accels();"
    s = app.read_text(encoding="utf-8")
    assert s.count(needle) == 1
    app.write_text(
        s.replace(needle, needle + "\n        crate::gtk_replay::install(self);"),
        encoding="utf-8",
    )
    env = dict(
        os.environ,
        CARGO_PROFILE_RELEASE_LTO="off",
        CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16",
        CARGO_PROFILE_RELEASE_DEBUG="0",
        CARGO_TARGET_DIR=str(ROOT / "target"),
    )
    subprocess.run(
        [
            "cargo",
            "build",
            "--release",
            "--locked",
            "--offline",
            "--manifest-path",
            tree / "Cargo.toml",
            "-p",
            "rnote",
        ],
        env=env,
        check=True,
    )
    runtime = tree / "runtime"
    if not runtime.exists():
        shutil.copytree("_mesonbuild/extreme-preview/win-runtime", runtime)
    exe = "rnote-plus-extreme.exe"
    shutil.copyfile(ROOT / "target/release" / exe, runtime / "bin" / exe)


if __name__ == "__main__":
    build(*sys.argv[1:])
