use std::env;
use std::path::{Path, PathBuf};

/// OCCT release used by cadrum. Update this tag when bumping OCCT versions.
/// `release_name()` derives the GitHub Release tag, the prebuilt tarball, and the
/// cache directory name from this.
const OCCT_VERSION: &str = "V8_0_1";

/// Build revision for prebuilt tarballs. Update this when making non-OCCT-breaking changes that require cache invalidation (e.g. patch updates, build script changes, EH encoding changes, etc).
const BUILD_REVISION: &str = "rev4";

fn release_name() -> String {
	let target = env::var("TARGET").unwrap();
	let crt_static = env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default().contains("crt-static");
	let target = match (env::var("CARGO_CFG_TARGET_ENV").as_deref(), crt_static) {
		(Ok("msvc"), true) => format!("{target}-MT"),
		(Ok("msvc"), false) => format!("{target}-MD"),
		_ => target,
	};
	format!("occt-{}_{}-{}", OCCT_VERSION.trim_start_matches(['V', 'v']), BUILD_REVISION, target.replace('-', "_"))
}

fn main() {
	println!("cargo:rerun-if-env-changed=OCCT_ROOT");
	println!("cargo:rerun-if-env-changed=CADRUM_PREBUILT_URL");
	println!("cargo:rerun-if-env-changed=CADRUM_PREBUILT_SHA256");
	println!("cargo:rerun-if-env-changed=CADRUM_BUNDLE_RUNTIME");

	if env::var("DOCS_RS").is_ok() {
		return;
	}

	let target = env::var("TARGET").unwrap();

	// Get occt_root directory whether the binary exist or not. If not, download or compile it.
	let effective_root = env::var("OCCT_ROOT")
		.map(|r| {
			let p = PathBuf::from(r);
			if p.is_relative() {
				env::current_dir().unwrap().join(p)
			} else {
				p
			}
		})
		.unwrap_or(cargo_target_dir(&target).join(release_name()));

	let occt = resolve_occt(&effective_root, &target);
	let [occt_include, occt_lib] = [&occt[0], &occt[1]];

	// Prebuilt tarball 作成時のみ host toolchain runtime を OCCT lib dir に同梱 (#89 / #147 対策)。
	// gate を切らないと source user 全員のホストランタイムが静的取り込みされてしまう。
	// 現 policy: mingw のみ GCC runtime を同梱 (Windows には安定した system libstdc++ が無い)。
	// Linux GNU は manylinux base gcc で古いシンボルのみ参照するので消費者の system libstdc++ に
	// 動的リンクさせ非同梱 (#147)。Windows MSVC は MSVC ランタイム、Mac は別系統。
	#[cfg(feature = "source")]
	if env::var("CADRUM_BUNDLE_RUNTIME").is_ok() {
		if target.ends_with("windows-gnu") {
			bundle_runtime_libs(&occt_lib, &["libstdc++.a", "libgcc.a", "libgcc_eh.a"], true);
		} else if target.starts_with("wasm32") {
			// -fwasm-exceptions ビルドの OCCT/libc++ が要求する eh 版ランタイムを同梱し prebuilt を
			// 自己完結化する（実測: 4 つ同梱すれば RUSTFLAGS 無しでリンク・実行できる）。
			// c++abi/unwind/c は外部 -l が出ないので prefix=true で walkdir に明示リンクさせる。
			// libc++ は link-cplusplus の `-l c++` が実名を要求するので prefix=false で実名のまま置く。
			bundle_runtime_libs(&occt_lib, &["libc++abi.a", "libunwind.a", "libc.a"], true);
			bundle_runtime_libs(&occt_lib, &["libc++.a"], false);
		}
	}

	link_occt_libraries(&occt_include, &occt_lib);
}

/// Derive the cargo target directory from `OUT_DIR`.
///
/// `OUT_DIR` is `<target_dir>/[<triple>/]<profile>/build/...`, with `<triple>/` present
/// under `--target`. The depth below `build/` grew in Rust 1.100, so anchor on `build`.
fn cargo_target_dir(target: &str) -> PathBuf {
	let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
	let build = out_dir.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).expect("unexpected OUT_DIR layout");
	let path_above_release_or_debug = build.parent().and_then(Path::parent).expect("unexpected OUT_DIR layout");
	if path_above_release_or_debug.file_name().is_some_and(|n| n == target) {
		path_above_release_or_debug.parent().unwrap().to_path_buf()
	} else {
		path_above_release_or_debug.to_path_buf()
	}
}

/// Resolve `[include_dir, lib_dir]` for OCCT.
///
///   1. Cache hit → use it
///   2. Cache miss + `source` → build from upstream sources
///   3. Cache miss otherwise → download prebuilt tarball
fn resolve_occt(effective_root: &Path, target: &str) -> Vec<PathBuf> {
	println!("cargo:rerun-if-changed={}", effective_root.display());

	match find_occt_whitelist(effective_root) {
		Some(dirs) => return dirs,
		None => {
			#[cfg(feature = "source")]
			{
				eprintln!("cargo:warning=OCCT cache miss at {} — building from source (this may take 10-30 minutes)", effective_root.display());
				return source::occt_from_source(effective_root).expect(&format!(
					"\nFailed to build OCCT from source for target `{}`.\n\
					 Check that a C/C++ toolchain and CMake are installed and on PATH,\n\
					 then re-run:\n\
					 \n    cargo build --features source\n",
					target
				));
			}
			#[cfg(not(feature = "source"))]
			{
				return occt_from_prebuilt(effective_root).expect(&format!(
					"\nFailed to download prebuilt OCCT for target `{}`.\n\
					 See README for the list of supported prebuilt targets, or enable\n\
					 the `source` feature to build OCCT from upstream sources:\n\
					 \n    cargo build --features source\n",
					target
				));
			}
		}
	}
}

fn find_occt_whitelist(occt_root: &Path) -> Option<Vec<PathBuf>> {
	let pick = |cands: &[PathBuf]| cands.iter().find(|p| p.exists()).cloned();
	// LICENSE_LGPL_21.txt / OCCT_LGPL_EXCEPTION.txt live at the install root on the
	// Windows CMake layout, but under share/doc/opencascade on the Unix layout used by
	// our Linux/wasm cross builds (OCCT CMakeLists.txt INSTALL_DIR_DOC).
	let contains = |parents: &[PathBuf], prefx: &str| -> Option<PathBuf> { parents.iter().find_map(|parent| std::fs::read_dir(parent).ok()?.filter_map(Result::ok).find_map(|e| e.file_name().to_string_lossy().contains(prefx).then_some(e.path()))) };
	let doc_dir = occt_root.join("share").join("doc").join("opencascade");
	// "OCCT-" so the source dir wins over OCCT_LGPL_EXCEPTION.txt whatever order read_dir yields.
	Some([pick(&[occt_root.join("include").join("opencascade"), occt_root.join("inc"), occt_root.join("include")])?, pick(&[occt_root.join("lib"), occt_root.join("win64").join("gcc").join("lib"), occt_root.join("win64").join("clang").join("lib"), occt_root.join("win64").join("vc14").join("lib")])?, contains(&[occt_root.to_path_buf()], "OCCT-")?, contains(&[occt_root.to_path_buf(), doc_dir.clone()], "LICENSE")?, contains(&[occt_root.to_path_buf(), doc_dir], "EXCEPTION")?].to_vec())
}

/// OCCT toolkits to link against (OCCT 7.8+ / 8.x naming).
const OCC_LIBS: &[&str] = &["TKernel", "TKMath", "TKBRep", "TKTopAlgo", "TKPrim", "TKBO", "TKBool", "TKShHealing", "TKMesh", "TKGeomBase", "TKGeomAlgo", "TKG3d", "TKG2d", "TKXSBase", "TKDE", "TKDECascade", "TKOffset", "TKFillet", "TKFeat", "TKDESTEP"];

/// Apply target-conditional C++ compiler flags through `apply`, which forwards each flag
/// to the concrete builder (`cc::Build::flag` for the wrapper, `cmake::Config::cxxflag` for
/// the OCCT source build). Shared so the wrapper and OCCT get identical flags — in particular
/// the same wasm EH encoding, which must match the legacy-built wasi-sdk eh sysroot (#199, #233).
fn apply_compiler_flags(mut apply: impl FnMut(&str)) {
	// MSVC: compile sources as UTF-8, and keep std::min/max off the STL vectorized helpers
	// (__std_min_4i etc.) in msvcp140, which impose a toolset floor on prebuilt consumers (#276).
	// /O2 /DNDEBUG: cmake-rs overwrites CMAKE_<LANG>_FLAGS_RELEASE on MSVC with opt-level-0 flags, so
	// OCCT was built /Od. /Zc:inline (a no-op under /Od) then drops unreferenced inline COMDATs (#337).
	if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
		apply("/utf-8");
		apply("/D_USE_STD_VECTOR_ALGORITHMS=0");
		apply("/O2");
		apply("/DNDEBUG");
		apply("/Zc:inline");
	}
	// wasm: force the legacy EH encoding, matching the legacy eh sysroot the cross image
	// self-builds (exnref needs a runtime opt-in; #233). No-op without -fwasm-exceptions.
	if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
		apply("-mllvm");
		apply("-wasm-use-legacy-eh=true");
	}
}

fn link_occt_libraries(occt_include: &Path, occt_lib_dir: &Path) {
	println!("cargo:rustc-link-search=native={}", occt_lib_dir.display());
	for lib in OCC_LIBS {
		println!("cargo:rustc-link-lib=static={}", lib);
	}

	// Tarball 側が "cadrum" を含む名前の static library を同梱していれば拾う。
	// 典型: mingw 向けに libcadrum_stdc++.a / libcadrum_gcc.a 等を同梱して、
	// ホスト側 GCC のバージョン差による libstdc++ ABI ミスマッチを回避する (#89)。
	// OCC_LIBS ループの後に置くので OCCT libs の未解決 symbol を後段で満たす順序になる。
	for entry in walkdir::WalkDir::new(occt_lib_dir).min_depth(1).max_depth(1).into_iter().flatten() {
		let Some(name) = entry.file_name().to_str() else { continue };
		if name.contains("cadrum") {
			let name = name.strip_prefix("lib").unwrap_or(name).strip_suffix(".a").or(name.strip_suffix(".lib")).unwrap_or(name);
			println!("cargo:rustc-link-lib=static={}", name);
		}
	}

	let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
	let is_mingw_like = target_env == "gnu" || target_env == "gnullvm";
	if is_mingw_like {
		println!("cargo:rustc-link-arg=-Wl,--allow-multiple-definition");
	}

	if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") && is_mingw_like {
		println!("cargo:rustc-link-arg=-static");
	}

	let mut build = cxx_build::bridge("src/ffi.rs");
	build.file("src/ffi.cpp").include(occt_include).std("c++17").define("_USE_MATH_DEFINES", None);

	apply_compiler_flags(|s| {
		build.flag(s);
	});

	build.compile(&release_name());
	println!("cargo:rerun-if-changed=src/ffi.rs");
	println!("cargo:rerun-if-changed=src/ffi.h");
	println!("cargo:rerun-if-changed=src/ffi.cpp");
}

/// Built-in SHA-256 checksums for official prebuilt OCCT tarballs (`<release_name>` -> hex).
/// Targets absent from this table require `CADRUM_PREBUILT_SHA256` or `--features source`.
#[cfg(not(feature = "source"))]
fn known_prebuilt_sha256(release: &str) -> Option<&'static str> {
	// 与上游 `lzpel/cadrum` tag `occt-8_0_1_rev4` Release 资产 digest 对齐。
	match release {
		"occt-8_0_1_rev4-aarch64_apple_darwin" => Some("a7027442e5c85a4fd7812dfe9123f86fa49861d97552adb405a6184a5b9fe0de"),
		"occt-8_0_1_rev4-aarch64_unknown_linux_gnu" => Some("40f41ae6d75b4f9113928d45a18f5ab632fdbaae23cd137e5bc04423944268a8"),
		"occt-8_0_1_rev4-wasm32_unknown_unknown" => Some("cacdc83becc9016da3938b7efb6f2aca96abf6687e4b2f05e482a8afd31b284f"),
		"occt-8_0_1_rev4-x86_64_apple_darwin" => Some("d70884e37f405c848f18e271fd570804dd13722c3efa63661f0213c09e1e3c53"),
		"occt-8_0_1_rev4-x86_64_pc_windows_gnu" => Some("7aec05ee25740cbaac461021ae12f425319c143886c182a1341f9625e69f55dd"),
		"occt-8_0_1_rev4-x86_64_pc_windows_msvc_MD" => Some("3239e3d740be45cffe22652474312bb97e893a6d2755745ecd4e7b8e3bfd622e"),
		"occt-8_0_1_rev4-x86_64_pc_windows_msvc_MT" => Some("07ba2e52032858527ca183c1f568b57f7a06d27b69e209289e7aade7dfd2b64d"),
		"occt-8_0_1_rev4-x86_64_unknown_linux_gnu" => Some("93ab160564adf0c2716a78d6c86053725c31df8a9b0117a69a673bdda953e406"),
		_ => None,
	}
}

#[cfg(not(feature = "source"))]
fn resolve_expected_prebuilt_sha256(release: &str, has_custom_url: bool) -> Result<String, String> {
	if let Ok(raw) = env::var("CADRUM_PREBUILT_SHA256") {
		let trimmed = raw.trim().to_ascii_lowercase();
		if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
			return Ok(trimmed);
		}
		return Err(format!("invalid CADRUM_PREBUILT_SHA256 `{raw}`: expected 64 hex chars"));
	}
	if has_custom_url {
		return Err("CADRUM_PREBUILT_URL requires CADRUM_PREBUILT_SHA256 to verify integrity".to_string());
	}
	known_prebuilt_sha256(release)
		.map(str::to_string)
		.ok_or_else(|| format!("no built-in SHA-256 checksum for prebuilt `{release}`; set CADRUM_PREBUILT_SHA256 or build with `--features source`"))
}

/// Provide OCCT into `effective_root` by downloading the prebuilt tarball for `TARGET`.
/// Paired with `occt_from_source` (selected by the `source` feature) in `resolve_occt`.
#[cfg(not(feature = "source"))]
fn occt_from_prebuilt(effective_root: &Path) -> Option<Vec<PathBuf>> {
	let release = release_name();
	let custom_url = env::var("CADRUM_PREBUILT_URL").ok();
	let expected_sha256 = match resolve_expected_prebuilt_sha256(&release, custom_url.is_some()) {
		Ok(hash) => hash,
		Err(e) => {
			eprintln!("cargo:warning=prebuilt download blocked: {e}");
			return None;
		}
	};

	// release tag = release_name() before its second `-` (target has no `-`)
	let url = match custom_url {
		Some(u) => u,
		None => {
			let tag_end = release.match_indices('-').nth(1).map(|(i, _)| i)?;
			format!("https://github.com/lzpel/cadrum/releases/download/{}/{}.tar.xz", &release[..tag_end], release)
		}
	};

	eprintln!("cargo:warning=Downloading prebuilt OCCT from {}", url);

	let parent = effective_root.parent()?;
	std::fs::create_dir_all(parent).ok()?;

	if let Err(e) = download_and_extract_tar_gz(&url, parent, Some(&expected_sha256)) {
		eprintln!("cargo:warning=prebuilt fetch failed: {}", e);
		return None;
	}

	let extracted = parent.join(&release);
	if !extracted.is_dir() {
		eprintln!("cargo:warning=prebuilt tarball missing expected top-level dir `{}`", release);
		return None;
	}

	if extracted != *effective_root {
		let _ = std::fs::remove_dir_all(effective_root);
		if let Err(e) = std::fs::rename(&extracted, effective_root) {
			eprintln!("cargo:warning=failed to move extracted OCCT into {}: {}", effective_root.display(), e);
			return None;
		}
	}

	find_occt_whitelist(effective_root)
}

/// Extract a `.tar.xz` (prebuilt) or `.tar.gz` (upstream OCCT source, `source` feature only) chosen by the URL suffix.
/// Verifies SHA-256 when `expected_sha256` is provided, and blocks path traversal / symlink entries during unpacking.
fn download_and_extract_tar_gz(url: &str, dest: &Path, expected_sha256: Option<&str>) -> Result<(), String> {
	let mut fetched = fetch(url)?;
	let mut raw_bytes = Vec::new();
	std::io::Read::read_to_end(&mut fetched, &mut raw_bytes).map_err(|e| format!("read archive failed: {e}"))?;

	if let Some(expected) = expected_sha256 {
		let actual = sha256_hex(&raw_bytes);
		if actual != expected {
			return Err(format!("SHA-256 mismatch for {url}: expected {expected}, got {actual}"));
		}
	}

	let cursor = std::io::Cursor::new(raw_bytes);
	let decoded: Box<dyn std::io::Read> = match url.rsplit('.').next() {
		Some("xz") => Box::new(lzma_rust2::XzReader::new(std::io::BufReader::new(cursor), true)),
		#[cfg(feature = "source")]
		Some("gz") => Box::new(flate2::read::GzDecoder::new(cursor)),
		_ => return Err(format!("unsupported archive suffix: {url}")),
	};
	safe_unpack_tar(tar::Archive::new(decoded), dest)
}

fn safe_unpack_tar<R: std::io::Read>(mut archive: tar::Archive<R>, dest: &Path) -> Result<(), String> {
	std::fs::create_dir_all(dest).map_err(|e| format!("create unpack dir failed: {e}"))?;
	let entries = archive.entries().map_err(|e| format!("read tar entries failed: {e}"))?;
	for entry_res in entries {
		let mut entry = entry_res.map_err(|e| format!("read tar entry failed: {e}"))?;
		let entry_type = entry.header().entry_type();
		if entry_type.is_symlink() || entry_type.is_hard_link() {
			let p = entry.path().map(|p| p.display().to_string()).unwrap_or_default();
			return Err(format!("blocked symlink/hardlink entry in archive: {p}"));
		}

		let rel_path = entry.path().map_err(|e| format!("invalid entry path: {e}"))?.into_owned();
		let mut clean_rel = PathBuf::new();
		for comp in rel_path.components() {
			match comp {
				std::path::Component::Normal(seg) => clean_rel.push(seg),
				std::path::Component::CurDir => {}
				std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_) => {
					return Err(format!("blocked path traversal entry in archive: {}", rel_path.display()));
				}
			}
		}
		if clean_rel.as_os_str().is_empty() {
			continue;
		}
		let out_path = dest.join(&clean_rel);
		if !out_path.starts_with(dest) {
			return Err(format!("blocked archive path escape: {}", out_path.display()));
		}

		if entry_type.is_dir() {
			std::fs::create_dir_all(&out_path).map_err(|e| format!("create dir {} failed: {e}", out_path.display()))?;
		} else if entry_type.is_file() {
			if let Some(parent) = out_path.parent() {
				std::fs::create_dir_all(parent).map_err(|e| format!("create parent {} failed: {e}", parent.display()))?;
			}
			let mut out_file = std::fs::File::create(&out_path).map_err(|e| format!("create file {} failed: {e}", out_path.display()))?;
			std::io::copy(&mut entry, &mut out_file).map_err(|e| format!("write file {} failed: {e}", out_path.display()))?;
		}
	}
	Ok(())
}

fn sha256_hex(data: &[u8]) -> String {
	const K: [u32; 64] = [
		0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
		0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
		0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
		0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
		0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
		0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
		0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
		0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
	];
	let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
	let bit_len = (data.len() as u64).wrapping_mul(8);
	let mut msg = Vec::with_capacity(data.len() + 72);
	msg.extend_from_slice(data);
	msg.push(0x80);
	while msg.len() % 64 != 56 {
		msg.push(0);
	}
	msg.extend_from_slice(&bit_len.to_be_bytes());
	for chunk in msg.chunks_exact(64) {
		let mut w = [0_u32; 64];
		for (i, word) in chunk.chunks_exact(4).enumerate() {
			w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
		}
		for i in 16..64 {
			let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
			let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
			w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
		}
		let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
		for i in 0..64 {
			let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
			let ch = (e & f) ^ ((!e) & g);
			let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
			let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
			let maj = (a & b) ^ (a & c) ^ (b & c);
			let temp2 = s0.wrapping_add(maj);
			hh = g;
			g = f;
			f = e;
			e = d.wrapping_add(temp1);
			d = c;
			c = b;
			b = a;
			a = temp1.wrapping_add(temp2);
		}
		h[0] = h[0].wrapping_add(a);
		h[1] = h[1].wrapping_add(b);
		h[2] = h[2].wrapping_add(c);
		h[3] = h[3].wrapping_add(d);
		h[4] = h[4].wrapping_add(e);
		h[5] = h[5].wrapping_add(f);
		h[6] = h[6].wrapping_add(g);
		h[7] = h[7].wrapping_add(hh);
	}
	let mut hex = String::with_capacity(64);
	for word in h {
		use std::fmt::Write;
		let _ = write!(hex, "{word:08x}");
	}
	hex
}

fn fetch(url: &str) -> Result<Box<dyn std::io::Read>, String> {
	match url.strip_prefix("file://") {
		Some(rest) => {
			let path: PathBuf = if rest.len() >= 3 && rest.starts_with('/') && rest.as_bytes()[2] == b':' { PathBuf::from(&rest[1..]) } else { PathBuf::from(rest) };
			Ok(Box::new(std::fs::File::open(&path).map_err(|e| format!("read {}: {}", path.display(), e))?))
		}
		None => Ok(Box::new(minreq::get(url).send_lazy().map_err(|e| e.to_string())?)),
	}
}

/// Bundle host toolchain runtime archives (`libs`) into the OCCT lib dir.
/// Triggered by `CADRUM_BUNDLE_RUNTIME` only — used by the prebuilt-tarball makefile
/// recipe so end users running source don't get their host runtime silently bundled.
/// See the call sites in `main`.
///
/// `prefix` controls the destination name:
/// - `true`  → copy as `libcadrum_*.a` so `link_occt_libraries`'s walkdir links it
///   explicitly (`-l cadrum_*`). This both avoids the linker auto-grabbing the host
///   runtime (#89) and is the *only* thing that links the archive in a clean
///   prebuilt-consumer build. Required for anything no external `-l` already requests
///   (GCC runtime, wasm libc++abi/unwind/c).
/// - `false` → copy under the real name so an externally-emitted `-l <name>` resolves it
///   via the occt lib-dir search path. Used for wasm `libc++.a`: cxx's link-cplusplus
///   unconditionally emits `-l c++`, which needs the real file name (renaming breaks it).
#[cfg(feature = "source")]
fn bundle_runtime_libs(occt_lib_dir: &Path, libs: &[&str], prefix: bool) {
	let compiler = cc::Build::new().get_compiler();
	// `to_command()` で target/sysroot 等のフラグごと probe する。wasm は --target/--sysroot 無しだと
	// -print-file-name が wasi-sysroot を解決できない（GNU は素の probe でも絶対パスが返る）。
	let probe = |lib: &str| -> PathBuf {
		let out = compiler.to_command().arg(format!("-print-file-name={}", lib)).output().expect("compiler probe failed");
		PathBuf::from(std::str::from_utf8(&out.stdout).unwrap().trim())
	};
	// wasm の wasi-sysroot は C++ ランタイムを lib/<triple>/{noeh,eh}/ に分け、-print-file-name は
	// noeh を返す（libunwind は解決すらできない）。OCCT は -fwasm-exceptions ビルドなので eh 版が要る。
	// triple 直下にあり確実に引ける libc.a から eh ディレクトリを導出し、各 lib は eh を優先する。
	// GNU 系は eh サブディレクトリが無いので probe 結果（従来通り）にフォールバックする。
	let libc = probe("libc.a");
	let eh_dir = libc.parent().map(|d| d.join("eh")).filter(|d| d.is_dir());
	for &lib in libs {
		let src = eh_dir.as_ref().map(|d| d.join(lib)).filter(|p| p.exists()).unwrap_or_else(|| probe(lib));
		// `-print-file-name=` は名前が見つからない時に lib 名そのものを返すので存在チェック必須
		if src.is_absolute() && src.exists() {
			let dst_name = if prefix { lib.replace("lib", "libcadrum_") } else { lib.to_string() };
			std::fs::copy(&src, occt_lib_dir.join(&dst_name)).unwrap();
		} else {
			eprintln!("cargo:warning=runtime lib not found: {}", lib);
		}
	}
}

// ---------------------------------------------------------------------------
// source: build OCCT from upstream sources.
// Dependencies on cmake and walkdir live here only.
// ---------------------------------------------------------------------------
#[cfg(feature = "source")]
mod source {
	use super::{download_and_extract_tar_gz, find_occt_whitelist, OCCT_VERSION, OCC_LIBS};
	use std::env;
	use std::path::{Path, PathBuf};

	/// Provide OCCT into `effective_root`: download source, patch, build with CMake, paired with `occt_from_prebuilt` (selected by the `source` feature) in `resolve_occt`.
	pub fn occt_from_source(effective_root: &Path) -> Option<Vec<PathBuf>> {
		if let Some(dirs) = find_occt_whitelist(effective_root) {
			return Some(dirs);
		}

		let occt_version = OCCT_VERSION;
		let occt_url = format!("https://github.com/Open-Cascade-SAS/OCCT/archive/refs/tags/{}.tar.gz", occt_version);

		if !walkdir::WalkDir::new(effective_root).max_depth(2).into_iter().any(|e| e.ok().is_some_and(|e| e.file_name() == "OCCT_LGPL_EXCEPTION.txt")) {
			eprintln!("Downloading OCCT {} from {} ...", occt_version, occt_url);
			download_and_extract_tar_gz(&occt_url, effective_root, None).expect("Failed to download/extract OCCT source tarball");
			eprintln!("OCCT source extracted successfully.");
		}

		let source_dir = std::fs::read_dir(effective_root).expect("Failed to read effective_root directory").flatten().find(|e| e.file_name().to_string_lossy().starts_with("OCCT") && e.path().is_dir()).map(|e| e.path()).expect("OCCT source directory not found after extraction");
		let mut patches = patch_from_files(&source_dir, &[include_str!("patches/pr1.patch"), include_str!("patches/pr2.patch"), include_str!("patches/pr3.patch")]);
		walk_occt_sources(&source_dir, |path| {
			if let Some(patched) = patch_or_none(path) {
				patches.insert(path.strip_prefix(&source_dir).expect("walked path escapes source_dir").to_path_buf(), patched);
			}
		});
		for (path, contents) in &patches {
			std::fs::write(source_dir.join(path), contents).expect("patch write failed");
			eprintln!("Patched {}", path.display());
		}

		eprintln!("Building OCCT with CMake (this may take a while)...");

		let mut cfg = cmake::Config::new(&source_dir);
		cfg.profile("Release")
			.define("BUILD_LIBRARY_TYPE", "Static")
			.define("CMAKE_INSTALL_PREFIX", effective_root.to_str().unwrap())
			.define("USE_FREETYPE", "OFF")
			.define("USE_FREEIMAGE", "OFF")
			.define("USE_OPENVR", "OFF")
			.define("USE_FFMPEG", "OFF")
			.define("USE_TBB", "OFF")
			.define("USE_VTK", "OFF")
			.define("USE_RAPIDJSON", "OFF")
			.define("USE_DRACO", "OFF")
			.define("USE_TK", "OFF")
			.define("USE_TCL", "OFF")
			.define("USE_XLIB", "OFF")
			.define("USE_OPENGL", "OFF")
			.define("USE_GLES2", "OFF")
			.define("USE_EGL", "OFF")
			.define("USE_D3D", "OFF")
			.define("BUILD_MODULE_FoundationClasses", "ON")
			.define("BUILD_MODULE_ModelingData", "ON")
			.define("BUILD_MODULE_ModelingAlgorithms", "ON")
			.define("BUILD_MODULE_DataExchange", "ON")
			.define("BUILD_MODULE_Visualization", "OFF")
			.define("BUILD_MODULE_ApplicationFramework", "OFF")
			.define("BUILD_MODULE_Draw", "OFF")
			.define("BUILD_DOC_Overview", "OFF")
			.define("BUILD_DOC_RefMan", "OFF")
			.define("BUILD_YACCLEX", "OFF")
			.define("BUILD_RESOURCES", "OFF")
			.define("BUILD_SAMPLES_MFC", "OFF")
			.define("BUILD_SAMPLES_QT", "OFF")
			.define("BUILD_Inspector", "OFF")
			.define("BUILD_ENABLE_FPE_SIGNAL_HANDLER", "OFF")
			.define("CMAKE_RC_FLAGS_INIT", "-C 1252");

		// cmake クレートは cc-rs の CC_<target>/CXX_<target> を CMAKE_C/CXX_COMPILER へ転送しない。
		// クロスツールチェインを env で差せるよう、ここで橋渡しする（target 非依存）。汎用(CC/CXX)
		// → target 固有(CC_<target>) の順で後勝ち。env が無い target(native 等)は何もせず cmake の
		// 既定探索に任せる。generator は CMAKE_GENERATOR env、target/sysroot 等は CFLAGS_/CXXFLAGS_<target>。
		// AR は転送しない: cmake は CMAKE_AR を PATH 解決せず bare 名だとリンクが壊れる。
		// CMAKE_C_COMPILER を指定すれば cmake が compiler prefix から正しい ar を自動導出する
		// （AR_<target> は cc-rs が src/ffi.cpp の archive に使うので無駄にはならない）。
		let tgt = env::var("TARGET").unwrap_or_default().replace('-', "_");
		for (cmake_key, base) in [("CMAKE_C_COMPILER", "CC"), ("CMAKE_CXX_COMPILER", "CXX")] {
			for name in [base.to_string(), format!("{base}_{tgt}")] {
				if let Ok(v) = env::var(&name) {
					cfg.define(cmake_key, &v);
				}
			}
		}

		// Same target-conditional flags as the wrapper (MSVC `/utf-8`, wasm exnref EH) so
		// OCCT's EH encoding matches the wrapper and the exnref eh sysroot (#199).
		super::apply_compiler_flags(|s| {
			cfg.cxxflag(s);
		});

		let occt_whitelist: Vec<PathBuf> = {
			let built = cfg.build();
			eprintln!("OCCT built at: {}", built.display());
			find_occt_whitelist(effective_root)?
		};

		fn prune_except(dir: &Path, whitelist: &[PathBuf], is_white: &dyn Fn(&Path) -> bool) -> std::io::Result<()> {
			for p in std::fs::read_dir(dir)?.filter_map(Result::ok).map(|v| v.path()) {
				let is_whitelisted = whitelist.iter().any(|w| w == &p || p.starts_with(w) || w.starts_with(&p)) || is_white(&p);
				if is_whitelisted && p.is_dir() {
					prune_except(&p, whitelist, is_white)?;
				} else if !is_whitelisted {
					if p.is_dir() {
						std::fs::remove_dir_all(&p)?;
					} else {
						std::fs::remove_file(&p)?;
					}
				}
			}
			Ok(())
		}
		// dir 以下を再帰的に走査し、whitelist以外を削除
		prune_except(&effective_root, &occt_whitelist, &|_| false).unwrap_or_default();
		// lib/ 以下でリンクしないものを削除。whitelist に含む lib のみをホワイトリストとして残す。
		prune_except(&occt_whitelist[1], &[], &|p| OCC_LIBS.iter().any(|lib| p.file_stem().unwrap_or_default().to_string_lossy().ends_with(lib))).unwrap_or_default();
		// LGPL 2.1 §2: keep only patched files; remove everything else.
		std::fs::remove_dir_all(&source_dir).expect("failed to clear OCCT source tree");
		for (path, contents) in &patches {
			let path = source_dir.join(path);
			std::fs::create_dir_all(path.parent().unwrap()).expect("failed to create patched source dir");
			std::fs::write(&path, contents).expect("patched source write failed");
		}
		Some(occt_whitelist)
	}

	/// unified diff 群を `source_dir` 下のソースに順に当て、(source_dir 相対パス, 適用後の内容)
	/// を返す。同じファイルを触る diff が続けば前の適用結果に重ねるので、上流でスタックした
	/// PR をそのまま並べられる。当たらなければ panic する: 黙って未適用の prebuilt を配ると
	/// 原因の切り分けができない。上流に取り込まれたら該当の一行を消すだけで撤退できる。
	fn patch_from_files(source_dir: &Path, diffs: &[&str]) -> std::collections::HashMap<PathBuf, String> {
		let mut patches = std::collections::HashMap::new();
		for chunk in diffs.iter().flat_map(|diff| diff.split("\ndiff --git ")) {
			let Some(head) = chunk.lines().find(|line| line.starts_with("+++ ")) else { continue };
			let target = head[4..].split('\t').next().unwrap_or_default().trim();
			let target = PathBuf::from(target.strip_prefix("b/").unwrap_or(target));
			let base = match patches.get(&target) {
				Some(patched) => String::clone(patched),
				None => std::fs::read_to_string(source_dir.join(&target)).unwrap_or_else(|e| panic!("patch target {} unreadable: {e}", target.display())),
			};
			let patched = diff_apply(&base, chunk).unwrap_or_else(|| panic!("patch does not apply to {}", target.display()));
			patches.insert(target, patched);
		}
		patches
	}

	/// unified diff を `content` に適用する。どれか一つでもハンクが当たらなければ `None`。
	/// ハンクの行番号は目安として扱い、位置がずれていれば近傍を探し直す(GNU patch 相当)。
	fn diff_apply(content: &str, diff: &str) -> Option<String> {
		let lines: Vec<&str> = content.lines().collect();
		let mut out: Vec<&str> = Vec::new();
		let mut cur = 0usize;
		let mut it = diff.lines().peekable();

		while let Some(header) = it.next() {
			let Some(rest) = header.strip_prefix("@@ -") else { continue };
			let hint: usize = rest.split([',', ' ']).next()?.parse().ok()?;

			let (mut old, mut new) = (Vec::new(), Vec::new());
			while let Some(body) = it.peek() {
				match body.as_bytes().first() {
					Some(b'-') => old.push(&body[1..]),
					Some(b'+') => new.push(&body[1..]),
					// 文脈行。git は末尾空白を落とすので長さ 0 の行も空の文脈行として扱う。
					Some(b' ') | None => {
						old.push(body.get(1..).unwrap_or(""));
						new.push(body.get(1..).unwrap_or(""));
					}
					Some(b'\\') => {} // "\ No newline at end of file"
					_ => break,
				}
				it.next();
			}

			// hint 位置から外側へ探す。直前のハンクの終端 `cur` より前には戻らない。
			let hint = hint.saturating_sub(1).max(cur);
			let find = |needle: &[&str]| {
				let last = lines.len().checked_sub(needle.len()).filter(|last| *last >= cur)?;
				let hint = hint.min(last);
				(0..=last - cur).flat_map(|d| [hint + d, hint.wrapping_sub(d)]).find(|&i| (cur..=last).contains(&i) && lines[i..i + needle.len()] == needle[..])
			};
			// `old` が無く `new` があるハンクは適用済み。読み飛ばして冪等にする(patch -N 相当)。
			let (at, taken) = match find(&old) {
				Some(at) => (at, old.len()),
				None => (find(&new)?, new.len()),
			};

			out.extend_from_slice(&lines[cur..at]);
			out.extend_from_slice(&new);
			cur = at + taken;
		}

		out.extend_from_slice(&lines[cur..]);
		let mut patched = out.join("\n");
		if content.ends_with('\n') {
			patched.push('\n');
		}
		Some(patched)
	}

	/// Walk the OCCT source tree.
	/// - `src/` and `adm/`: recurse and yield every **file**
	/// - other top-level directories: yield the **directory** itself
	/// - top-level files: skipped
	fn walk_occt_sources(source_dir: &Path, mut f: impl FnMut(&Path)) {
		for entry in walkdir::WalkDir::new(source_dir).min_depth(1).max_depth(1).into_iter().flatten() {
			match entry {
				entry if "src|adm".contains(&*entry.file_name().to_string_lossy()) => {
					for child in walkdir::WalkDir::new(entry.path()).into_iter().flatten() {
						if child.file_type().is_file() {
							f(child.path());
						}
					}
				}
				entry if entry.file_type().is_dir() => f(entry.path()),
				_ => {}
			}
		}
	}

	/// OS 依存(OSD)層など OS API を直接使う OCCT 実装ファイル。全 target で body-stub 化し
	/// （シグネチャは残しリンク用シンボルを維持）、STUB_DROP_HEADERS の #include を外す。
	/// cadrum の公開 I/O はストリームベースで OSD ファイル層を通らず、テストも std::fs で
	/// バイト列を読み書きするので、source にこのスタブを当てても cargo test で検証できる。
	/// 性能の要 OSD_ThreadPool / OSD_Parallel(_Threads/_TBB) / OSD_Thread は意図的に非対象。
	const OSD_POSIX_STUBS: &[&str] = &["OSD_File.cxx", "OSD_Directory.cxx", "OSD_DirectoryIterator.cxx", "OSD_FileIterator.cxx", "OSD_FileNode.cxx", "OSD_Path.cxx", "OSD_Protection.cxx", "OSD_Process.cxx", "OSD_Host.cxx", "OSD_Disk.cxx", "OSD_Environment.cxx", "OSD_signal.cxx", "OSD_Chronometer.cxx", "OSD_MemInfo.cxx", "OSD_SharedLibrary.cxx", "Message_PrinterSystemLog.cxx", "STEPConstruct_AP203Context.cxx"];

	/// 上記スタブから外す、環境により不在のヘッダ（wasm に無い等）。
	/// native では既存ヘッダを消すだけで無害（body-stub 済みなので参照されない）。
	const STUB_DROP_HEADERS: &[&str] = &["netdb.h", "sys/socket.h", "arpa/inet.h", "net/if.h", "ifaddrs.h", "pwd.h", "grp.h", "dlfcn.h", "sys/statvfs.h", "sys/mount.h", "syslog.h"];

	/// Return the patched content for a file if it needs patching, `None` otherwise.
	/// Pure function — does not write to disk. 全 target 共通（target 分岐なし）。
	fn patch_or_none(path: &Path) -> Option<String> {
		let name = path.file_name()?.to_str()?;

		match name {
			"XCAFDoc_VisMaterial.cxx" => Some(stub_content(path, true)),
			"XCAFPrs_Texture.cxx" => Some(stub_content(path, false)),

			"Standard_StackTrace.cxx" => {
				let stubbed = stub_content(path, true);
				Some(comment_out_include_in(&stubbed, "execinfo.h"))
			}

			// OSD/POSIX 依存ファイル: body-stub + 不在ヘッダ除去（全 target 共通）。
			n if OSD_POSIX_STUBS.contains(&n) => {
				let mut s = stub_content(path, true);
				for h in STUB_DROP_HEADERS {
					s = comment_out_include_in(&s, h);
				}
				Some(s)
			}

			// Windows 専用 OSD 実装。windows.h + SEH(__try/__except) を含み body-stub できない
			// ため空ファイル化（Windows 以外ではコンパイルされず無害）。
			"OSD_WNT.cxx" => Some(stub_content(path, false)),

			// OCC_CONVERT_SIGNALS(signal→例外変換) を全 target で無効化。OSD_signal スタブ化と整合。
			//
			// このアームは「dead」ではなく実際に生きている: occt_defs_flags.cmake は OCCT 8.0.1 に
			// 存在し `add_definitions(-DOCC_CONVERT_SIGNALS)` を含むため、ここで実際にコメントアウトされる。
			// #209 はこれを dead と判断して削除したが、検証が wasm のみで、windows-gnu (mingw) ビルドでは
			// 経路が生きていた。外すと OCCT が setjmp/longjmp ベースの Standard_ErrorHandler を使い、
			// mingw 新版が廃止した `_setjmp` への未定義参照が出てリンク不能になる (rev3 の windows-gnu 回帰)。
			"occt_defs_flags.cmake" => {
				let content = std::fs::read_to_string(path).ok()?;
				let needle = "add_definitions(-DOCC_CONVERT_SIGNALS)";
				let replacement = "# add_definitions(-DOCC_CONVERT_SIGNALS)  # patched out by cadrum build.rs";
				if content.contains(needle) {
					Some(content.replace(needle, replacement))
				} else if content.contains(replacement) {
					Some(content) // already patched — keep as-is
				} else {
					None
				}
			}

			// Drop the only TKXCAF symbol TKDESTEP's STEP path pulls in, so TKXCAF and its OCAF
			// chain stay out of the link; cadrum never passes an XCAFDoc_VisMaterial.
			"STEPConstruct_RenderingProperties.cxx" => {
				let content = std::fs::read_to_string(path).ok()?;
				Some(content.replace("Init(theMaterial->ConvertToCommonMaterial());", "// Init(theMaterial->ConvertToCommonMaterial());  // patched out by cadrum build.rs"))
			}

			_ => None,
		}
	}

	/// Generate stubbed content for a C++ source file without writing to disk.
	fn stub_content(path: &Path, keep_signatures: bool) -> String {
		let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs().to_string()).unwrap_or_else(|_| "unknown".to_string());
		let description = if keep_signatures { "method bodies stubbed" } else { "file emptied" };
		let header = format!("// Stubbed by cadrum build.rs at unix={unix}: {description}.\n");

		if keep_signatures {
			let content = std::fs::read_to_string(path).expect("Failed to read file for stubbing");
			header + &stub_all_top_level_bodies(&content)
		} else {
			header
		}
	}

	/// Comment out `#include <header>` in a string and return the result.
	fn comment_out_include_in(content: &str, header: &str) -> String {
		let needle = format!("#include <{}>", header);
		let replacement = format!("// {} (patched out by cadrum build.rs)", needle);
		content.replace(&needle, &replacement)
	}

	fn lex_normalize(content: &str) -> String {
		let bytes = content.as_bytes();
		let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
		let mut i = 0;
		let mut at_line_start = true;

		let push_blank = |out: &mut Vec<u8>, b: u8| {
			out.push(if b == b'\n' { b'\n' } else { b' ' });
		};

		while i < bytes.len() {
			let c = bytes[i];

			if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
				while i < bytes.len() && bytes[i] != b'\n' {
					out.push(b' ');
					i += 1;
				}
				continue;
			}
			if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
				out.push(b' ');
				out.push(b' ');
				i += 2;
				while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
					push_blank(&mut out, bytes[i]);
					i += 1;
				}
				if i + 1 < bytes.len() {
					out.push(b' ');
					out.push(b' ');
					i += 2;
				} else {
					while i < bytes.len() {
						push_blank(&mut out, bytes[i]);
						i += 1;
					}
				}
				continue;
			}
			if c == b'"' {
				out.push(b' ');
				i += 1;
				while i < bytes.len() && bytes[i] != b'"' {
					if bytes[i] == b'\\' && i + 1 < bytes.len() {
						out.push(b' ');
						push_blank(&mut out, bytes[i + 1]);
						i += 2;
					} else {
						push_blank(&mut out, bytes[i]);
						i += 1;
					}
				}
				if i < bytes.len() {
					out.push(b' ');
					i += 1;
				}
				continue;
			}
			if c == b'\'' {
				out.push(b' ');
				i += 1;
				while i < bytes.len() && bytes[i] != b'\'' {
					if bytes[i] == b'\\' && i + 1 < bytes.len() {
						out.push(b' ');
						out.push(b' ');
						i += 2;
					} else {
						out.push(b' ');
						i += 1;
					}
				}
				if i < bytes.len() {
					out.push(b' ');
					i += 1;
				}
				continue;
			}
			if at_line_start && c == b'#' {
				while i < bytes.len() {
					if bytes[i] == b'\n' {
						let mut k = i;
						while k > 0 && (bytes[k - 1] == b' ' || bytes[k - 1] == b'\t') {
							k -= 1;
						}
						let continued = k > 0 && bytes[k - 1] == b'\\';
						out.push(b'\n');
						i += 1;
						if !continued {
							break;
						}
					} else {
						out.push(b' ');
						i += 1;
					}
				}
				at_line_start = true;
				continue;
			}

			if c == b'\n' {
				at_line_start = true;
			} else if !c.is_ascii_whitespace() {
				at_line_start = false;
			}
			out.push(c);
			i += 1;
		}

		debug_assert_eq!(out.len(), bytes.len(), "lex_normalize must preserve byte length");
		String::from_utf8(out).expect("lex_normalize produced invalid utf-8")
	}

	/// `)` の直後（`rest`）が「引数リストを閉じた後の末尾」かどうかを判定する。
	/// 末尾修飾子（`const`/`volatile`/`noexcept`/`override`/`final`/`mutable`/`&`/`&&`、
	/// および `noexcept(...)`/`throw(...)` の例外指定）だけを読み飛ばしてシグネチャ終端に
	/// 達するか、`->`（末尾戻り値型）で始まれば true。返り値型中の `(`（`Handle(X)` 等）は
	/// `)` の後ろに関数名が続くので false になる。
	fn is_parameter_list_tail(rest: &str) -> bool {
		let mut s = rest.trim_start();
		loop {
			if s.is_empty() || s.starts_with("->") {
				return true;
			}
			// コンストラクタ初期化リスト（`) : Base(x), member(y)`）が続く `)` も引数リスト。
			// `::`（名前修飾）と区別するため単独 `:` のみを見る。これを引数リストと認めないと
			// 初期化リスト内の `(...)` を引数リストと誤認し、コンストラクタに `{ return {}; }` を
			// 付けて MSVC C2534/C2562 になる。
			if s.starts_with(':') && !s.starts_with("::") {
				return true;
			}
			// `noexcept(...)` / `throw(...)`: 括弧ごと読み飛ばす。
			let mut consumed = false;
			for kw in ["noexcept", "throw"] {
				if let Some(after) = s.strip_prefix(kw) {
					let after = after.trim_start();
					if let Some(inner) = after.strip_prefix('(') {
						let b = inner.as_bytes();
						let mut depth = 1usize;
						let mut k = 0;
						while k < b.len() && depth > 0 {
							match b[k] {
								b'(' => depth += 1,
								b')' => depth -= 1,
								_ => {}
							}
							k += 1;
						}
						s = inner[k..].trim_start();
						consumed = true;
						break;
					}
				}
			}
			if consumed {
				continue;
			}
			// 単独の末尾修飾子キーワード / 参照修飾子（長い `&&` を先に判定）。
			let mut stripped = false;
			for kw in ["const", "volatile", "noexcept", "override", "final", "mutable", "&&", "&"] {
				if let Some(after) = s.strip_prefix(kw) {
					let boundary = after.chars().next().map_or(true, |c| !(c.is_ascii_alphanumeric() || c == '_'));
					if boundary {
						s = after.trim_start();
						stripped = true;
						break;
					}
				}
			}
			if !stripped {
				return false;
			}
		}
	}

	fn stub_body_for_sig(sig: &str) -> &'static str {
		let sig_norm: String = {
			let mut s = sig.to_string();
			loop {
				let next = s.replace(" ::", "::").replace(":: ", "::");
				if next == s {
					break s;
				}
				s = next;
			}
		};

		// 引数リストの `(` を構造的に探す。返り値型に現れる `(`（`Handle(X)`・`decltype(...)`・
		// ALL_CAPS マクロ・`operator()` 等）を関数引数の `(` と誤認しないよう、対応する `)` の
		// 後続が「末尾修飾子だけ→終端／`->`」になっているものを引数リストと判定する。返り値型側の
		// `(` はその `)` の後ろに必ず関数名（修飾子でない識別子）が続くので除外される。マクロ名の
		// 列挙に依存しないためコンパイラ非依存。
		let paren_pos = {
			let bytes = sig_norm.as_bytes();
			let mut cursor = 0;
			loop {
				let Some(off) = sig_norm[cursor..].find('(') else {
					return "{}";
				};
				let pos = cursor + off;
				let mut depth = 1;
				let mut j = pos + 1;
				while j < bytes.len() && depth > 0 {
					match bytes[j] {
						b'(' => depth += 1,
						b')' => depth -= 1,
						_ => {}
					}
					j += 1;
				}
				if is_parameter_list_tail(&sig_norm[j..]) {
					break pos;
				}
				cursor = j;
			}
		};
		let head_full = sig_norm[..paren_pos].trim();
		// シグネチャは物理行をまたいで折り返されることがある（clang-format は長い
		// `ReturnType Class::Method` を `::` 直後や返り値型の後で改行する）。最終行だけを
		// 採ると返り値型が失われ、値を返す関数を void と誤判定して `{}` を出力し
		// MSVC C4716「must return a value」になる。全空白を 1 スペースに畳み、`::` 周りを
		// 詰めて 1 論理行にしてから処理する。
		let head_joined = head_full.split_whitespace().collect::<Vec<_>>().join(" ");
		let head_tight = {
			let mut s = head_joined;
			loop {
				let next = s.replace(" ::", "::").replace(":: ", "::");
				if next == s {
					break s;
				}
				s = next;
			}
		};
		let head = head_tight.as_str();
		if head.is_empty() {
			return "{}";
		}

		let hb = head.as_bytes();
		let mut start = hb.len();
		while start > 0 {
			let c = hb[start - 1];
			if c.is_ascii_alphanumeric() || c == b'_' || c == b':' || c == b'~' {
				start -= 1;
			} else {
				break;
			}
		}
		let name = &head[start..];
		let return_part = head[..start].trim();

		if name.contains('~') {
			return "{}";
		}
		let segs: Vec<&str> = name.split("::").collect();
		if segs.len() >= 2 && segs[segs.len() - 1] == segs[segs.len() - 2] {
			return "{}";
		}
		if return_part.is_empty() {
			return "{}";
		}

		let rb = return_part.as_bytes();
		let is_ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
		let mut idx = 0;
		while let Some(off) = return_part[idx..].find("void") {
			let pos = idx + off;
			let end = pos + 4;
			let before_ok = pos == 0 || !is_ident(rb[pos - 1]);
			let after_ok = end >= rb.len() || !is_ident(rb[end]);
			if before_ok && after_ok {
				let mut j = end;
				while j < rb.len() && rb[j].is_ascii_whitespace() {
					j += 1;
				}
				if j >= rb.len() || (rb[j] != b'*' && rb[j] != b'&') {
					return "{}";
				}
			}
			idx = end;
		}

		"{ return {}; }"
	}

	fn stub_all_top_level_bodies(content: &str) -> String {
		let normalized = lex_normalize(content);
		let nb = normalized.as_bytes();
		let mut result = String::new();
		let mut depth = 0usize;
		let mut i = 0;
		let mut last_end = 0;

		while i < nb.len() {
			match nb[i] {
				b'{' if depth == 0 => {
					let brace_pos = i;
					let prefix_norm = &normalized[last_end..brace_pos];
					let sig = prefix_norm.rfind(|c| c == ';' || c == '}').map(|p| &prefix_norm[p + 1..]).unwrap_or(prefix_norm);

					let trimmed = sig.trim_end();
					let last_line = trimmed.rsplit('\n').next().unwrap_or(trimmed).trim();
					let is_function = {
						let mut t = last_line;
						loop {
							let prev_len = t.len();
							for kw in ["const", "override", "final", "noexcept", "mutable", "volatile", "= 0", "=0"] {
								if t.ends_with(kw) {
									t = t[..t.len() - kw.len()].trim_end();
									break;
								}
							}
							if t.len() == prev_len {
								break;
							}
						}
						t.ends_with(')')
					};
					let is_var_init = trimmed.ends_with('=') || !is_function;

					depth = 1;
					i += 1;
					while i < nb.len() && depth > 0 {
						match nb[i] {
							b'{' => depth += 1,
							b'}' => depth -= 1,
							_ => {}
						}
						i += 1;
					}

					if is_var_init {
						continue;
					}

					let stub_body = stub_body_for_sig(sig);
					result.push_str(&content[last_end..brace_pos]);
					result.push_str(stub_body);
					last_end = i;
					continue;
				}
				b'{' => depth += 1,
				b'}' => {
					if depth > 0 {
						depth -= 1;
					}
				}
				_ => {}
			}
			i += 1;
		}
		result.push_str(&content[last_end..]);
		result
	}
}
