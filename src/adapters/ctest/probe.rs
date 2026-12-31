//! Exercise the selected compiler, assembler and linker without repository code.
use super::*;
use options::Language;

pub(super) fn check(mut request: Request) -> Result<()> {
    request.validate_profile()?;
    let expected = request.expected.take();
    let mut languages = request.options.languages.clone();
    if let Some(bound) = &expected {
        for lang in [Language::C, Language::Cxx] {
            if bound
                .toolchain
                .contains_key(&format!("{}.path", lang.cmake()))
            {
                languages.insert(lang);
            }
        }
    }
    let list = languages
        .iter()
        .map(|l| l.cmake())
        .collect::<Vec<_>>()
        .join(" ");
    let mut source = format!(
        "cmake_minimum_required(VERSION 3.21)\nproject(probe LANGUAGES {})\n",
        if list.is_empty() { "NONE" } else { &list }
    );
    for language in languages {
        let file = match language {
            Language::C => "probe.c",
            Language::Cxx => "probe.cpp",
        };
        fs::write(file, "int main(void) {return 0;}\n")?;
        source.push_str(&format!(
            "add_executable(probe_{} {file})\n",
            language.cmake()
        ));
    }
    fs::write("CMakeLists.txt", source)?;
    // Presets and definitions belong to the actual project only.
    request.options.configure_preset = None;
    request.options.definitions.clear();
    let observed = native::configure(&request, &mut PhaseTotal::default())?;
    if !list.is_empty() {
        let status = Command::new("cmake")
            .args(["--build", BUILD, "--parallel", "1"])
            .status()?;
        if !status.success() {
            return Err(invalid(format!(
                "{list} compile / assemble / link: {status}"
            )));
        }
    }
    if let Some(bound) = expected {
        if observed.ctest != bound.ctest || observed.cmake != bound.cmake {
            return Err(invalid("CMake or CTest version differs from discovery"));
        }
        for (key, value) in &bound.toolchain {
            if (matches!(key.as_str(), "generator" | "arch" | "gcov")
                || key.starts_with("C.")
                || key.starts_with("CXX."))
                && observed.toolchain.get(key) != Some(value)
            {
                return Err(invalid(format!(
                    "different toolchain {key} (expected {value})"
                )));
            }
        }
    }
    Ok(())
}
