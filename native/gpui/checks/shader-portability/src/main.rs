use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    thread,
};

use naga::{
    AddressSpace, ArraySize, BinaryOperator, Expression, Function, Handle, ImageClass, Literal,
    MathFunction, Module, ScalarKind, ShaderStage, Span, Type, TypeInner, UnaryOperator,
    back::{glsl, hlsl, msl, spv},
    front::wgsl,
    proc::{BoundsCheckPolicies, BoundsCheckPolicy},
    valid::{Capabilities, FunctionInfo, ModuleInfo, ValidationFlags, Validator},
};

const MAX_SAMPLED_TEXTURES_PER_STAGE: usize = 16;
/// DX12 FXC Shader Model 5.0 rejects fixed-size arrays with more than 65,536
/// elements in uniform/storage buffers (`error X3059`).
const MAX_FXC_ARRAY_ELEMENTS: u32 = 65_536;

const SPV_VERSIONS: [(u8, u8); 7] = [(1, 0), (1, 1), (1, 2), (1, 3), (1, 4), (1, 5), (1, 6)];
const SPV_RAY_VERSIONS: [(u8, u8); 3] = [(1, 4), (1, 5), (1, 6)];

const WORLD_FILES: &[&str] = &[
    "native/scenery/src/vista/fold.wgsl",
    "native/scenery/src/material.wgsl",
    "native/scenery/src/vista.wgsl",
    "native/scenery/src/vista/township.wgsl",
    "native/scenery/src/fire.wgsl",
    "native/gpui/src/render/sky.wgsl",
    "native/gpui/src/render/light.wgsl",
    "native/gpui/src/render/thoroughfare.wgsl",
    "native/gpui/src/render/frame.wgsl",
    "native/gpui/src/render/harmonics.wgsl",
    "native/gpui/src/render/practicals.wgsl",
    "native/gpui/src/render/flora.wgsl",
    "native/gpui/src/render/glass.wgsl",
    "native/gpui/src/render/fountain.wgsl",
    "native/gpui/src/render/hotel.wgsl",
    "native/gpui/src/render/stonework.wgsl",
    "native/gpui/src/render/joinery.wgsl",
    "native/gpui/src/render/textiles.wgsl",
    "native/gpui/src/render/canvases.wgsl",
    "native/gpui/src/render/people.wgsl",
    "native/gpui/src/render/tulle.wgsl",
    "native/gpui/src/render/rime.wgsl",
    "native/gpui/src/render/traces.wgsl",
    "native/gpui/src/render/singe.wgsl",
    "native/gpui/src/render/plume.wgsl",
    "native/gpui/src/render/garment.wgsl",
    "native/gpui/src/render/estuary.wgsl",
    "native/gpui/src/hyperhotel/palais.wgsl",
    "native/gpui/src/render/mobius.wgsl",
    "native/gpui/src/render/waterloop.wgsl",
    "native/gpui/src/render/portals.wgsl",
    "native/gpui/src/render/spillway.wgsl",
    "native/gpui/src/render/townlife.wgsl",
    "native/gpui/src/render/weather.wgsl",
    "native/gpui/src/render/coachwork.wgsl",
];

const GRADING_FILES: &[&str] = &[
    "native/gpui/src/render/frame.wgsl",
    "native/gpui/src/render/film.wgsl",
    "native/gpui/src/render/optics.wgsl",
    "native/gpui/src/render/anamorphic.wgsl",
    "native/gpui/src/render/flux.wgsl",
    "native/gpui/src/render/haze.wgsl",
];

const TEMPORAL_FILES: &[&str] = &[
    "native/gpui/src/render/frame.wgsl",
    "native/gpui/src/render/temporal.wgsl",
];

const FLUID_FILES: &[&str] = &[
    "native/gpui/src/render/globe.wgsl",
    "native/gpui/src/render/fluid.wgsl",
];

const LIQUID_FILES: &[&str] = &[
    "native/gpui/src/render/frame.wgsl",
    "native/gpui/src/render/globe.wgsl",
    "native/gpui/src/render/liquid.wgsl",
];

const GATHER_FILES: &[&str] = &[
    "native/gpui/src/render/frame.wgsl",
    "native/gpui/src/render/harmonics.wgsl",
    "native/gpui/src/render/gather.wgsl",
];

const RAYS_FILES: &[&str] = &[
    "native/gpui/src/render/frame.wgsl",
    "native/gpui/src/render/harmonics.wgsl",
    "native/gpui/src/render/sight.wgsl",
    "native/gpui/src/render/rays.wgsl",
];

const MIRRORED_FILES: &[&str] = &[
    "native/gpui/src/render/frame.wgsl",
    "native/gpui/src/render/sight.wgsl",
    "native/gpui/src/render/mirrored.wgsl",
];

const STUDIO_FILES: &[&str] = &[
    "native/scenery/src/material.wgsl",
    "native/scenery/src/fire.wgsl",
    "native/scenery/examples/studio.wgsl",
];

struct Cli {
    repo_root: PathBuf,
    check_glsl: bool,
    check_glslang_hlsl: bool,
    check_vulkan_env: bool,
    help: bool,
}

impl Cli {
    fn parse() -> Self {
        let mut repo_root: Option<PathBuf> = None;
        let mut check_glsl = false;
        let mut check_glslang_hlsl = false;
        let mut check_vulkan_env = false;
        let mut help = false;

        let args: Vec<String> = env::args().skip(1).collect();
        let mut idx = 0;
        while idx < args.len() {
            match args[idx].as_str() {
                "--root" => {
                    if let Some(p) = args.get(idx + 1) {
                        repo_root = Some(PathBuf::from(p));
                        idx += 1;
                    }
                }
                "--glsl" => check_glsl = true,
                "--glslang-hlsl" => check_glslang_hlsl = true,
                "--vulkan-env" => check_vulkan_env = true,
                "-h" | "--help" => help = true,
                _ => {}
            }
            idx += 1;
        }

        Self {
            repo_root: repo_root.unwrap_or_else(default_repo_root),
            check_glsl,
            check_glslang_hlsl,
            check_vulkan_env,
            help,
        }
    }
}

fn default_repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for ancestor in manifest_dir.ancestors() {
        if ancestor.join("native/gpui/src/render/hotel.wgsl").is_file() {
            return ancestor.to_path_buf();
        }
    }
    env::current_dir().expect("unable to determine current working directory")
}

struct SourceSegment {
    rel_path: String,
    start: usize,
    end: usize,
}

struct ComposedModule {
    name: String,
    source: String,
    segments: Vec<SourceSegment>,
}

impl ComposedModule {
    fn build(repo_root: &Path, name: &str, preamble: &str, files: &[&str]) -> Result<Self, String> {
        let mut source = String::new();
        let mut segments = Vec::new();
        if !preamble.is_empty() {
            source.push_str(preamble);
            if !preamble.ends_with('\n') {
                source.push('\n');
            }
        }
        for (idx, rel) in files.iter().enumerate() {
            if idx > 0 {
                source.push('\n');
            }
            let full = repo_root.join(rel);
            let content = fs::read_to_string(&full)
                .map_err(|e| format!("failed to read {}: {e}", full.display()))?;
            let start = source.len();
            source.push_str(&content);
            let end = source.len();
            segments.push(SourceSegment {
                rel_path: (*rel).to_string(),
                start,
                end,
            });
        }
        Ok(Self {
            name: name.to_string(),
            source,
            segments,
        })
    }

    fn locate(&self, span: Span) -> Option<(String, usize, String)> {
        let range = span.to_range()?;
        let seg = self
            .segments
            .iter()
            .find(|s| range.start >= s.start && range.start < s.end)?;
        let prefix = &self.source[seg.start..range.start];
        let line_no = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
        let line_start = prefix
            .rfind('\n')
            .map(|i| seg.start + i + 1)
            .unwrap_or(seg.start);
        let line_end = self.source[range.start..seg.end]
            .find('\n')
            .map(|i| range.start + i)
            .unwrap_or(seg.end);
        let line_text = self.source[line_start..line_end].trim().to_string();
        Some((seg.rel_path.clone(), line_no, line_text))
    }

    fn snippet(&self, span: Span) -> String {
        span.to_range()
            .and_then(|r| self.source.get(r))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct FindingKey {
    kind: &'static str,
    file: String,
    line: usize,
    detail: String,
}

#[derive(Debug, Default, Clone)]
struct StageResourceCounts {
    sampled_textures: usize,
    storage_textures: usize,
    samplers: usize,
    uniform_buffers: usize,
    storage_buffers: usize,
}

struct ExternalTools {
    spirv_val: Option<PathBuf>,
    glslang: Option<PathBuf>,
}

impl ExternalTools {
    fn detect() -> Self {
        Self {
            spirv_val: find_tool("spirv-val"),
            glslang: find_tool("glslangValidator"),
        }
    }
}

fn find_tool(name: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    for dir in env::split_paths(&paths) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

fn run_spirv_val(tool: &Path, target_env: &str, words: &[u32]) -> Result<(), String> {
    let mut child = Command::new(tool)
        .args(["--target-env", target_env, "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to launch {}: {e}", tool.display()))?;

    {
        let stdin = child
            .stdin
            .as_mut()
            .ok_or_else(|| "spirv-val stdin unavailable".to_string())?;
        let mut bytes = Vec::with_capacity(words.len() * 4);
        for w in words {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        stdin
            .write_all(&bytes)
            .map_err(|e| format!("failed to write SPIR-V bytes to spirv-val: {e}"))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed waiting on spirv-val: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        Err(msg)
    }
}

fn vulkan_env_for_spv(version: (u8, u8)) -> Option<&'static str> {
    match version {
        (1, 0) => Some("vulkan1.0"),
        (1, 3) => Some("vulkan1.1"),
        (1, 5) => Some("vulkan1.2"),
        (1, 6) => Some("vulkan1.3"),
        _ => None,
    }
}

fn run_glslang_glsl(tool: &Path, stage: ShaderStage, glsl_source: &str) -> Result<(), String> {
    let stage_arg = match stage {
        ShaderStage::Vertex => "vert",
        ShaderStage::Fragment => "frag",
        ShaderStage::Compute => "comp",
        _ => return Ok(()),
    };
    let mut child = Command::new(tool)
        .args(["--stdin", "-S", stage_arg])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to launch {}: {e}", tool.display()))?;

    {
        let stdin = child
            .stdin
            .as_mut()
            .ok_or_else(|| "glslangValidator stdin unavailable".to_string())?;
        stdin
            .write_all(glsl_source.as_bytes())
            .map_err(|e| format!("failed writing GLSL to glslangValidator: {e}"))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed waiting on glslangValidator: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        Err(msg)
    }
}

fn run_glslang_hlsl(
    tool: &Path,
    stage: ShaderStage,
    entry_point: &str,
    hlsl_source: &str,
) -> Result<(), String> {
    let stage_arg = match stage {
        ShaderStage::Vertex => "vert",
        ShaderStage::Fragment => "frag",
        ShaderStage::Compute => "comp",
        _ => return Ok(()),
    };
    let mut child = Command::new(tool)
        .args([
            "-D",
            "-V",
            "--stdin",
            "-S",
            stage_arg,
            "-e",
            entry_point,
            "--target-env",
            "vulkan1.2",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to launch {}: {e}", tool.display()))?;

    {
        let stdin = child
            .stdin
            .as_mut()
            .ok_or_else(|| "glslangValidator stdin unavailable".to_string())?;
        stdin
            .write_all(hlsl_source.as_bytes())
            .map_err(|e| format!("failed writing HLSL to glslangValidator: {e}"))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed waiting on glslangValidator: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        Err(msg)
    }
}

fn float_constant(module: &Module, func: &Function, handle: Handle<Expression>) -> Option<f64> {
    match func.expressions[handle] {
        Expression::Literal(Literal::F32(v)) => Some(f64::from(v)),
        Expression::Literal(Literal::F64(v)) => Some(v),
        Expression::Literal(Literal::AbstractFloat(v)) => Some(v),
        Expression::Constant(c) => const_expr_float(module, module.constants[c].init),
        Expression::Splat { value, .. } => float_constant(module, func, value),
        Expression::ZeroValue(_) => Some(0.0),
        Expression::Unary {
            op: UnaryOperator::Negate,
            expr,
        } => float_constant(module, func, expr).map(|v| -v),
        _ => None,
    }
}

fn const_expr_float(module: &Module, handle: Handle<Expression>) -> Option<f64> {
    match module.global_expressions[handle] {
        Expression::Literal(Literal::F32(v)) => Some(f64::from(v)),
        Expression::Literal(Literal::F64(v)) => Some(v),
        Expression::Literal(Literal::AbstractFloat(v)) => Some(v),
        Expression::Splat { value, .. } => const_expr_float(module, value),
        Expression::ZeroValue(_) => Some(0.0),
        Expression::Unary {
            op: UnaryOperator::Negate,
            expr,
        } => const_expr_float(module, expr).map(|v| -v),
        _ => None,
    }
}

fn is_unit_bounded_trig(func: &Function, handle: Handle<Expression>) -> bool {
    matches!(
        func.expressions[handle],
        Expression::Math {
            fun: MathFunction::Sin | MathFunction::Cos,
            ..
        }
    )
}

/// Checks if `expr` is of the form `c * sin(...)` or `sin(...) * c` (or cos)
/// and returns `|c|`.
fn scaled_trig_amplitude(
    module: &Module,
    func: &Function,
    handle: Handle<Expression>,
) -> Option<f64> {
    if is_unit_bounded_trig(func, handle) {
        return Some(1.0);
    }
    if let Expression::Binary {
        op: BinaryOperator::Multiply,
        left,
        right,
    } = func.expressions[handle]
    {
        if is_unit_bounded_trig(func, left) {
            return float_constant(module, func, right).map(f64::abs);
        }
        if is_unit_bounded_trig(func, right) {
            return float_constant(module, func, left).map(f64::abs);
        }
    }
    None
}

/// Returns `Some(reason)` if a `pow(base, exp)` base expression structurally
/// constructs a signed / potentially-negative quantity (undefined / NaN in DX12
/// HLSL `pow` and Vulkan SPIR-V `GLSL.std.450 Pow` when base < 0).
fn suspicious_pow_base(
    module: &Module,
    func: &Function,
    handle: Handle<Expression>,
) -> Option<&'static str> {
    match func.expressions[handle] {
        Expression::Literal(Literal::F32(v)) if v < 0.0 => Some("negative literal base"),
        Expression::Literal(Literal::F64(v)) if v < 0.0 => Some("negative literal base"),
        Expression::Literal(Literal::AbstractFloat(v)) if v < 0.0 => Some("negative literal base"),
        Expression::Unary {
            op: UnaryOperator::Negate,
            ..
        } => Some("negated base expression"),
        Expression::Math {
            fun:
                MathFunction::Abs
                | MathFunction::Length
                | MathFunction::Distance
                | MathFunction::Saturate
                | MathFunction::Exp
                | MathFunction::Exp2
                | MathFunction::Sqrt
                | MathFunction::InverseSqrt
                | MathFunction::SmoothStep
                | MathFunction::Step,
            ..
        } => None,
        Expression::Math {
            fun: MathFunction::Max,
            arg,
            arg1: Some(arg1),
            ..
        } => {
            let left_nonneg = float_constant(module, func, arg).is_some_and(|v| v >= 0.0);
            let right_nonneg = float_constant(module, func, arg1).is_some_and(|v| v >= 0.0);
            if left_nonneg || right_nonneg {
                None
            } else {
                suspicious_pow_base(module, func, arg)
                    .or_else(|| suspicious_pow_base(module, func, arg1))
            }
        }
        Expression::Math {
            fun: MathFunction::Clamp,
            arg1: Some(min_bound),
            ..
        } => {
            if float_constant(module, func, min_bound).is_some_and(|v| v >= 0.0) {
                None
            } else {
                Some("clamp() lower bound is not proven >= 0")
            }
        }
        Expression::Math {
            fun:
                MathFunction::Sin
                | MathFunction::Cos
                | MathFunction::Tan
                | MathFunction::Asin
                | MathFunction::Atan
                | MathFunction::Atan2,
            ..
        } => Some("signed trig result passed directly to pow()"),
        Expression::Binary {
            op: BinaryOperator::Subtract,
            left,
            right,
        } => {
            // 1. Complementary [0,1] factor (`1.0 - facing`, `1.0 - saturate(...)`, etc.)
            if float_constant(module, func, left).is_some_and(|v| v >= 1.0 - 1e-6) {
                return None;
            }
            // 2. Non-negative shifted trig (`c0 - c1 * cos(...)` with `c0 >= |c1|`)
            if let (Some(c0), Some(amp)) = (
                float_constant(module, func, left),
                scaled_trig_amplitude(module, func, right),
            ) && c0 >= amp - 1e-6
            {
                return None;
            }
            Some("signed subtraction base can go negative (NaN in HLSL/SPIR-V pow)")
        }
        Expression::Binary {
            op: BinaryOperator::Add,
            left,
            right,
        } => {
            if let (Some(c0), Some(amp)) = (
                float_constant(module, func, left),
                scaled_trig_amplitude(module, func, right),
            ) && c0 >= amp - 1e-6
            {
                return None;
            }
            if let (Some(c0), Some(amp)) = (
                float_constant(module, func, right),
                scaled_trig_amplitude(module, func, left),
            ) && c0 >= amp - 1e-6
            {
                return None;
            }
            suspicious_pow_base(module, func, left)
                .or_else(|| suspicious_pow_base(module, func, right))
        }
        Expression::Binary {
            op: BinaryOperator::Multiply,
            left,
            right,
        } => {
            if left == right {
                return None;
            }
            suspicious_pow_base(module, func, left)
                .or_else(|| suspicious_pow_base(module, func, right))
        }
        Expression::Binary {
            op: BinaryOperator::Divide,
            left,
            right,
        } => suspicious_pow_base(module, func, left)
            .or_else(|| suspicious_pow_base(module, func, right)),
        Expression::Splat { value, .. } | Expression::Swizzle { vector: value, .. } => {
            suspicious_pow_base(module, func, value)
        }
        Expression::Compose { ref components, .. } => components
            .iter()
            .find_map(|&c| suspicious_pow_base(module, func, c)),
        Expression::Select { accept, reject, .. } => suspicious_pow_base(module, func, accept)
            .or_else(|| suspicious_pow_base(module, func, reject)),
        _ => None,
    }
}

fn scalar_kind_of(ty: &TypeInner) -> Option<ScalarKind> {
    match *ty {
        TypeInner::Scalar(s) | TypeInner::Vector { scalar: s, .. } => Some(s.kind),
        _ => None,
    }
}

fn inspect_function_ir(
    composed: &ComposedModule,
    module: &Module,
    func: &Function,
    fn_info: &FunctionInfo,
    findings: &mut BTreeSet<FindingKey>,
) {
    for (expr_handle, expr) in func.expressions.iter() {
        match *expr {
            Expression::Math {
                fun: MathFunction::Pow,
                arg,
                ..
            } => {
                if let Some(reason) = suspicious_pow_base(module, func, arg) {
                    let span = func.expressions.get_span(expr_handle);
                    let (file, line, line_text) = composed
                        .locate(span)
                        .unwrap_or_else(|| (composed.name.clone(), 0, composed.snippet(span)));
                    findings.insert(FindingKey {
                        kind: "pow-negative-base",
                        file,
                        line,
                        detail: format!("{reason} — `{line_text}`"),
                    });
                }
            }
            Expression::ImageLoad {
                coordinate,
                array_index,
                level,
                ..
            } => {
                let coord_kind = scalar_kind_of(fn_info[coordinate].ty.inner_with(&module.types));
                let array_kind = array_index
                    .and_then(|ai| scalar_kind_of(fn_info[ai].ty.inner_with(&module.types)));
                let level_kind =
                    level.and_then(|lv| scalar_kind_of(fn_info[lv].ty.inner_with(&module.types)));

                if coord_kind == Some(ScalarKind::Uint) || array_kind == Some(ScalarKind::Uint) {
                    let span = func.expressions.get_span(expr_handle);
                    let (file, line, line_text) = composed
                        .locate(span)
                        .unwrap_or_else(|| (composed.name.clone(), 0, composed.snippet(span)));
                    findings.insert(FindingKey {
                        kind: "textureLoad-unsigned-coord",
                        file,
                        line,
                        detail: format!(
                            "unsigned textureLoad operand (coord={coord_kind:?}, array={array_kind:?}, level={level_kind:?}); use vec2i/i32 for SPIR-V & cross-backend portability — `{line_text}`"
                        ),
                    });
                }
            }
            _ => {}
        }
    }
}

fn locate_first(composed: &ComposedModule, spans: &[Span]) -> (String, usize, String) {
    for &span in spans {
        if let Some(loc) = composed.locate(span) {
            return loc;
        }
    }
    let snippet = spans
        .iter()
        .map(|&span| composed.snippet(span))
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    (composed.name.clone(), 0, snippet)
}

#[allow(clippy::too_many_arguments)]
fn walk_fxc_array_type(
    composed: &ComposedModule,
    module: &Module,
    ty_handle: Handle<Type>,
    space_label: &'static str,
    path: &str,
    enclosing_span: Span,
    gv_span: Span,
    in_progress: &mut BTreeSet<Handle<Type>>,
    findings: &mut BTreeSet<FindingKey>,
) {
    if !in_progress.insert(ty_handle) {
        return;
    }

    let ty = &module.types[ty_handle];
    let ty_span = module.types.get_span(ty_handle);

    match ty.inner {
        TypeInner::Struct { ref members, .. } => {
            let struct_span = if ty_span.is_defined() {
                ty_span
            } else {
                enclosing_span
            };
            for (idx, member) in members.iter().enumerate() {
                let member_name = member
                    .name
                    .as_deref()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("field_{idx}"));
                let member_path = format!("{path}.{member_name}");
                walk_fxc_array_type(
                    composed,
                    module,
                    member.ty,
                    space_label,
                    &member_path,
                    struct_span,
                    gv_span,
                    in_progress,
                    findings,
                );
            }
        }
        TypeInner::Array { base, size, .. } => {
            if let ArraySize::Constant(len) = size
                && len.get() > MAX_FXC_ARRAY_ELEMENTS
            {
                let (file, line, line_text) =
                    locate_first(composed, &[ty_span, enclosing_span, gv_span]);
                findings.insert(FindingKey {
                    kind: "dx12-fxc-x3059",
                    file,
                    line,
                    detail: format!(
                        "fixed-size array `{path}` in {space_label} buffer has {} elements (> DX12 FXC SM 5.0 limit {MAX_FXC_ARRAY_ELEMENTS}, error X3059); split into nested 2D row struct/arrays — `{line_text}`",
                        len.get()
                    ),
                });
            }
            let elem_path = format!("{path}[]");
            walk_fxc_array_type(
                composed,
                module,
                base,
                space_label,
                &elem_path,
                enclosing_span,
                gv_span,
                in_progress,
                findings,
            );
        }
        _ => {}
    }

    in_progress.remove(&ty_handle);
}

/// Detects fixed-size WGSL arrays in uniform/storage globals or structs with
/// more than `MAX_FXC_ARRAY_ELEMENTS` (65,536) elements, which trigger DX12
/// FXC Shader Model 5.0 `error X3059`.
fn inspect_fxc_array_limits(
    composed: &ComposedModule,
    module: &Module,
    findings: &mut BTreeSet<FindingKey>,
) {
    let mut in_progress = BTreeSet::new();
    for (gv_handle, gv) in module.global_variables.iter() {
        let space_label = match gv.space {
            AddressSpace::Uniform => "uniform",
            AddressSpace::Storage { .. } => "storage",
            _ => continue,
        };
        let gv_name = gv.name.as_deref().unwrap_or("<unnamed>");
        let gv_span = module.global_variables.get_span(gv_handle);
        walk_fxc_array_type(
            composed,
            module,
            gv.ty,
            space_label,
            gv_name,
            gv_span,
            gv_span,
            &mut in_progress,
            findings,
        );
    }
}

fn count_entry_point_resources(module: &Module, ep_info: &FunctionInfo) -> StageResourceCounts {
    let mut counts = StageResourceCounts::default();
    for (handle, gv) in module.global_variables.iter() {
        if ep_info[handle].is_empty() {
            continue;
        }
        match gv.space {
            AddressSpace::Uniform => counts.uniform_buffers += 1,
            AddressSpace::Storage { .. } => counts.storage_buffers += 1,
            AddressSpace::Handle => match module.types[gv.ty].inner {
                TypeInner::Image {
                    class: ImageClass::Sampled { .. } | ImageClass::Depth { .. },
                    ..
                } => counts.sampled_textures += 1,
                TypeInner::Image {
                    class: ImageClass::Storage { .. },
                    ..
                } => counts.storage_textures += 1,
                TypeInner::Sampler { .. } => counts.samplers += 1,
                _ => {}
            },
            _ => {}
        }
    }
    counts
}

fn stage_label(stage: ShaderStage) -> &'static str {
    match stage {
        ShaderStage::Vertex => "vertex",
        ShaderStage::Fragment => "fragment",
        ShaderStage::Compute => "compute",
        _ => "other",
    }
}

fn collect_repo_wgsl_files(repo_root: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if name == "target" || name == ".scratch" || name == ".git" {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().and_then(|s| s.to_str()) == Some("wgsl")
                && let Ok(rel) = path.strip_prefix(root)
            {
                out.insert(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(repo_root, &repo_root.join("native"), &mut found);
    found
}

struct ModuleReport {
    name: String,
    ep_count: usize,
    hlsl_ok: bool,
    spv_ok: bool,
    msl_ok: bool,
    glsl_status: Option<bool>,
    peak_sampled: usize,
    peak_ep: String,
    stage_peaks: BTreeMap<&'static str, (usize, String)>,
    findings: BTreeSet<FindingKey>,
    errors: Vec<String>,
}

fn check_module(
    repo_root: &Path,
    tools: &ExternalTools,
    cli: &Cli,
    name: &str,
    preamble: &str,
    files: &[&str],
    ray_query: bool,
) -> ModuleReport {
    let mut report = ModuleReport {
        name: name.to_string(),
        ep_count: 0,
        hlsl_ok: false,
        spv_ok: false,
        msl_ok: false,
        glsl_status: None,
        peak_sampled: 0,
        peak_ep: String::new(),
        stage_peaks: BTreeMap::new(),
        findings: BTreeSet::new(),
        errors: Vec::new(),
    };

    let composed = match ComposedModule::build(repo_root, name, preamble, files) {
        Ok(c) => c,
        Err(e) => {
            report.errors.push(e);
            return report;
        }
    };

    // 1. Parse WGSL
    let module = match wgsl::parse_str(&composed.source) {
        Ok(m) => m,
        Err(e) => {
            report.errors.push(format!(
                "WGSL parse error:\n{}",
                e.emit_to_string(&composed.source)
            ));
            return report;
        }
    };

    // 2. Validate against portable WebGPU baseline capabilities (or RAY_QUERY for optional ray modules)
    let caps = if ray_query {
        Capabilities::RAY_QUERY
    } else {
        Capabilities::empty()
    };
    let mut validator = Validator::new(ValidationFlags::all(), caps);
    let info: ModuleInfo = match validator.validate(&module) {
        Ok(i) => i,
        Err(e) => {
            report.errors.push(format!(
                "naga::valid error:\n{}",
                e.emit_to_string(&composed.source)
            ));
            return report;
        }
    };
    let (module, info) = if !module.overrides.is_empty() {
        match naga::back::pipeline_constants::process_overrides(
            &module,
            &info,
            None,
            &naga::back::PipelineConstants::default(),
        ) {
            Ok((m, i)) => (m.into_owned(), i.into_owned()),
            Err(e) => {
                report.errors.push(format!("process_overrides failed: {e}"));
                return report;
            }
        }
    } else {
        (module, info)
    };

    report.ep_count = module.entry_points.len();

    // 3. Semantic IR lints (negative-base pow, unsigned textureLoad coords, DX12 FXC X3059)
    inspect_fxc_array_limits(&composed, &module, &mut report.findings);
    for (fn_handle, func) in module.functions.iter() {
        inspect_function_ir(
            &composed,
            &module,
            func,
            &info[fn_handle],
            &mut report.findings,
        );
    }
    for (ep_idx, ep) in module.entry_points.iter().enumerate() {
        inspect_function_ir(
            &composed,
            &module,
            &ep.function,
            info.get_entry_point(ep_idx),
            &mut report.findings,
        );
    }

    // 4. Resource binding budget check (max_sampled_textures_per_shader_stage <= 16)
    for (ep_idx, ep) in module.entry_points.iter().enumerate() {
        let counts = count_entry_point_resources(&module, info.get_entry_point(ep_idx));
        let stage_name = stage_label(ep.stage);
        if counts.sampled_textures > report.peak_sampled {
            report.peak_sampled = counts.sampled_textures;
            report.peak_ep = format!("{stage_name}:{}", ep.name);
        }
        let entry = report
            .stage_peaks
            .entry(stage_name)
            .or_insert_with(|| (0, String::new()));
        if counts.sampled_textures > entry.0 {
            *entry = (counts.sampled_textures, format!("{name}::{}", ep.name));
        }
        if counts.sampled_textures > MAX_SAMPLED_TEXTURES_PER_STAGE {
            report.errors.push(format!(
                "resource limit exceeded in {stage_name} entry point `{}`: {} sampled textures > limit {MAX_SAMPLED_TEXTURES_PER_STAGE} (storage_tex={}, samplers={}, ubos={}, ssbos={})",
                ep.name,
                counts.sampled_textures,
                counts.storage_textures,
                counts.samplers,
                counts.uniform_buffers,
                counts.storage_buffers
            ));
        }
    }

    // 5. HLSL SM 5.1 & SM 6.0 codegen (SM 6.5 for optional ray-query modules)
    report.hlsl_ok = true;
    let sms: &[(&str, hlsl::ShaderModel)] = if ray_query {
        &[("SM 6.5", hlsl::ShaderModel::V6_5)]
    } else {
        &[
            ("SM 5.1", hlsl::ShaderModel::V5_1),
            ("SM 6.0", hlsl::ShaderModel::V6_0),
        ]
    };
    for &(sm_label, sm) in sms {
        let opts = hlsl::Options {
            shader_model: sm,
            fake_missing_bindings: true,
            ..Default::default()
        };
        let pipe_opts = hlsl::PipelineOptions::default();
        let mut out = String::new();
        let mut writer = hlsl::Writer::new(&mut out, &opts, &pipe_opts);
        match writer.write(&module, &info, None) {
            Ok(reflection) => {
                for (idx, ep_res) in reflection.entry_point_names.iter().enumerate() {
                    if let Err(err) = ep_res {
                        report.hlsl_ok = false;
                        report.errors.push(format!(
                            "HLSL {sm_label} entry point `{}` failed: {err}",
                            module.entry_points[idx].name
                        ));
                    }
                }
                if cli.check_glslang_hlsl
                    && sm == hlsl::ShaderModel::V6_0
                    && let Some(glslang) = &tools.glslang
                {
                    for (idx, ep_res) in reflection.entry_point_names.iter().enumerate() {
                        if let Ok(ep_name) = ep_res
                            && let Err(err) = run_glslang_hlsl(
                                glslang,
                                module.entry_points[idx].stage,
                                ep_name,
                                &out,
                            )
                        {
                            report.hlsl_ok = false;
                            report.errors.push(format!(
                                "glslangValidator HLSL {sm_label} `{ep_name}` failed: {err}"
                            ));
                        }
                    }
                }
            }
            Err(err) => {
                report.hlsl_ok = false;
                report
                    .errors
                    .push(format!("HLSL {sm_label} codegen failed: {err}"));
            }
        }
    }

    // 6. SPIR-V 1.0..=1.6 (Restrict AND Unchecked) + optional spirv-val (spv + vulkan target envs)
    report.spv_ok = true;
    let mut spv_val_failures: BTreeMap<(&'static str, String), Vec<String>> = BTreeMap::new();
    for (policy_name, policy) in [
        ("Restrict", BoundsCheckPolicy::Restrict),
        ("Unchecked", BoundsCheckPolicy::Unchecked),
    ] {
        let policies = BoundsCheckPolicies {
            index: policy,
            buffer: policy,
            image_load: policy,
            binding_array: policy,
        };
        let spv_versions: &[(u8, u8)] = if ray_query {
            &SPV_RAY_VERSIONS
        } else {
            &SPV_VERSIONS
        };
        for &ver in spv_versions {
            let opts = spv::Options {
                lang_version: ver,
                fake_missing_bindings: true,
                bounds_check_policies: policies,
                ..Default::default()
            };
            match spv::write_vec(&module, &info, &opts, None) {
                Ok(words) => {
                    if let Some(spv_val) = &tools.spirv_val {
                        let spv_env = format!("spv{}.{}", ver.0, ver.1);
                        if let Err(msg) = run_spirv_val(spv_val, &spv_env, &words) {
                            report.spv_ok = false;
                            spv_val_failures
                                .entry((policy_name, msg))
                                .or_default()
                                .push(spv_env);
                        } else if cli.check_vulkan_env
                            && let Some(vk_env) = vulkan_env_for_spv(ver)
                            && let Err(msg) = run_spirv_val(spv_val, vk_env, &words)
                        {
                            report.spv_ok = false;
                            spv_val_failures
                                .entry((policy_name, msg))
                                .or_default()
                                .push(vk_env.to_string());
                        }
                    }
                }
                Err(err) => {
                    report.spv_ok = false;
                    report.errors.push(format!(
                        "SPIR-V {}.{} ({policy_name}) codegen failed: {err}",
                        ver.0, ver.1
                    ));
                }
            }
        }
    }
    for ((policy_name, msg), envs) in spv_val_failures {
        report.errors.push(format!(
            "spirv-val ({policy_name}, [{}]): {msg}",
            envs.join(", ")
        ));
    }

    // 7. MSL 2.4 codegen
    report.msl_ok = true;
    let msl_opts = msl::Options {
        lang_version: (2, 4),
        fake_missing_bindings: true,
        ..Default::default()
    };
    let msl_pipe = msl::PipelineOptions::default();
    match msl::write_string(&module, &info, &msl_opts, &msl_pipe) {
        Ok((_, tinfo)) => {
            for (idx, ep_res) in tinfo.entry_point_names.iter().enumerate() {
                if let Err(err) = ep_res {
                    report.msl_ok = false;
                    report.errors.push(format!(
                        "MSL 2.4 entry point `{}` failed: {err}",
                        module.entry_points[idx].name
                    ));
                }
            }
        }
        Err(err) => {
            report.msl_ok = false;
            report.errors.push(format!("MSL 2.4 codegen failed: {err}"));
        }
    }

    // 8. Optional GLSL 450 Core + glslangValidator (opt-in via --glsl; note OpenGL GLSL
    // lacks depth textureLoad used by the grading module on Metal/DX12/Vulkan).
    if cli.check_glsl {
        let mut glsl_ok = true;
        let glsl_opts = glsl::Options {
            version: glsl::Version::Desktop(450),
            ..Default::default()
        };
        let glsl_policies = BoundsCheckPolicies {
            index: BoundsCheckPolicy::Restrict,
            buffer: BoundsCheckPolicy::Restrict,
            image_load: BoundsCheckPolicy::Restrict,
            binding_array: BoundsCheckPolicy::Restrict,
        };
        for ep in &module.entry_points {
            let glsl_pipe = glsl::PipelineOptions {
                shader_stage: ep.stage,
                entry_point: ep.name.clone(),
                multiview: None,
            };
            let mut glsl_src = String::new();
            match glsl::Writer::new(
                &mut glsl_src,
                &module,
                &info,
                &glsl_opts,
                &glsl_pipe,
                glsl_policies,
            )
            .and_then(|mut w| w.write())
            {
                Ok(_) => {
                    if let Some(glslang) = &tools.glslang
                        && let Err(err) = run_glslang_glsl(glslang, ep.stage, &glsl_src)
                    {
                        glsl_ok = false;
                        report.errors.push(format!(
                            "glslangValidator GLSL 450 `{}` failed: {err}",
                            ep.name
                        ));
                    }
                }
                Err(err) => {
                    glsl_ok = false;
                    report
                        .errors
                        .push(format!("GLSL 450 codegen `{}` failed: {err}", ep.name));
                }
            }
        }
        report.glsl_status = Some(glsl_ok);
    }

    report
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.help {
        println!(
            "Usage: check-shaders.sh [--root <repo-root>] [--glsl] [--glslang-hlsl]\n\
             \n\
             Validates all 8 composed WGSL shader modules against:\n\
               - naga::front::wgsl + naga::valid (portable WebGPU baseline capabilities)\n\
               - HLSL SM 5.1 & SM 6.0 codegen\n\
               - SPIR-V 1.0..1.6 codegen (BoundsCheckPolicy::Restrict and Unchecked) + spirv-val\n\
               - MSL 2.4 codegen\n\
               - Semantic IR checks: negative-base pow(), unsigned textureLoad() coords, DX12 FXC X3059 (>65,536 array elements)\n\
               - WebGPU max_sampled_textures_per_shader_stage <= {MAX_SAMPLED_TEXTURES_PER_STAGE} headroom\n\
             \n\
             Optional flags:\n\
               --vulkan-env     Also run spirv-val with Vulkan target envs (vulkan1.0..1.3)\n\
               --glsl           Also emit GLSL 450 Core and validate with glslangValidator\n\
               --glslang-hlsl   Also pass emitted HLSL SM 6.0 through glslangValidator -D"
        );
        return ExitCode::SUCCESS;
    }

    let tools = ExternalTools::detect();

    println!("=== Borrowed Sleep WGSL Cross-Backend Shader Portability Check ===");
    println!("Repo root : {}", cli.repo_root.display());
    println!(
        "Tooling   : naga 31.0.1 | spirv-val={} | glslangValidator={}",
        tools
            .spirv_val
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "not found (skipping external SPIR-V validation)".into()),
        tools
            .glslang
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "not found".into()),
    );
    println!();

    let specs: Vec<(&str, String, &[&str], bool)> = vec![
        (
            "world(lamps=false,core=false)",
            "const MADE_LIGHTS:bool=false;\nconst CORE_ONLY:bool=false;\n".into(),
            WORLD_FILES,
            false,
        ),
        (
            "world(lamps=true,core=false)",
            "const MADE_LIGHTS:bool=true;\nconst CORE_ONLY:bool=false;\n".into(),
            WORLD_FILES,
            false,
        ),
        (
            "world(lamps=false,core=true)",
            "const MADE_LIGHTS:bool=false;\nconst CORE_ONLY:bool=true;\n".into(),
            WORLD_FILES,
            false,
        ),
        (
            "world(lamps=true,core=true)",
            "const MADE_LIGHTS:bool=true;\nconst CORE_ONLY:bool=true;\n".into(),
            WORLD_FILES,
            false,
        ),
        ("grading", String::new(), GRADING_FILES, false),
        ("temporal", String::new(), TEMPORAL_FILES, false),
        ("fluid", String::new(), FLUID_FILES, false),
        ("liquid", String::new(), LIQUID_FILES, false),
        (
            "probe",
            String::new(),
            &["native/gpui/src/render/probe.wgsl"],
            false,
        ),
        (
            "skylight",
            String::new(),
            &["native/gpui/src/render/skylight.wgsl"],
            false,
        ),
        (
            "spectrum",
            String::new(),
            &["native/gpui/src/render/spectrum.wgsl"],
            false,
        ),
        ("gather", String::new(), GATHER_FILES, false),
        ("rays", "enable wgpu_ray_query;\n".into(), RAYS_FILES, true),
        (
            "mirrored",
            "enable wgpu_ray_query;\n".into(),
            MIRRORED_FILES,
            true,
        ),
        ("studio", String::new(), STUDIO_FILES, false),
    ];

    let mut covered_files: BTreeSet<String> = BTreeSet::new();
    for (_, _, files, _) in &specs {
        for &f in *files {
            covered_files.insert(f.to_string());
        }
    }
    let all_wgsl = collect_repo_wgsl_files(&cli.repo_root);
    let uncovered: Vec<&String> = all_wgsl.difference(&covered_files).collect();
    if !uncovered.is_empty() {
        println!("Note: uncovered .wgsl files in native/:");
        for f in uncovered {
            println!("  - {f}");
        }
        println!();
    }

    // Run all composed modules concurrently while preserving deterministic report order.
    let reports: Vec<ModuleReport> = thread::scope(|s| {
        let handles: Vec<_> = specs
            .iter()
            .map(|(name, preamble, files, ray_query)| {
                let repo_root = &cli.repo_root;
                let tools = &tools;
                let cli = &cli;
                s.spawn(move || {
                    check_module(repo_root, tools, cli, name, preamble, files, *ray_query)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("shader check thread panicked"))
            .collect()
    });

    let mut total_errors: usize = 0;
    let mut semantic_findings: BTreeSet<FindingKey> = BTreeSet::new();
    let mut peak_sampled: BTreeMap<&'static str, (usize, String)> = BTreeMap::new();

    for report in &reports {
        semantic_findings.extend(report.findings.iter().cloned());
        for (&stage, (count, owner)) in &report.stage_peaks {
            let entry = peak_sampled
                .entry(stage)
                .or_insert_with(|| (0, String::new()));
            if *count > entry.0 {
                *entry = (*count, owner.clone());
            }
        }

        let status = if report.errors.is_empty() {
            "PASS"
        } else {
            "FAIL"
        };
        let headroom = MAX_SAMPLED_TEXTURES_PER_STAGE.saturating_sub(report.peak_sampled);
        let glsl_col = match report.glsl_status {
            Some(true) => " | GLSL=ok",
            Some(false) => " | GLSL=ERR",
            None => "",
        };
        println!(
            "[{status}] {:<30} | eps={:<2} | HLSL={} | SPV={} | MSL={}{glsl_col} | sampled={}/{MAX_SAMPLED_TEXTURES_PER_STAGE} (headroom={}, peak={})",
            report.name,
            report.ep_count,
            if report.hlsl_ok { "ok" } else { "ERR" },
            if report.spv_ok { "ok" } else { "ERR" },
            if report.msl_ok { "ok" } else { "ERR" },
            report.peak_sampled,
            headroom,
            if report.peak_ep.is_empty() {
                "none"
            } else {
                &report.peak_ep
            }
        );
        for err in &report.errors {
            eprintln!("       -> {err}");
        }
        total_errors += report.errors.len();
    }

    println!();
    println!(
        "=== Sampled Texture Stage Headroom (WebGPU Limit: {MAX_SAMPLED_TEXTURES_PER_STAGE}) ==="
    );
    for (stage, (peak, owner)) in &peak_sampled {
        let headroom = MAX_SAMPLED_TEXTURES_PER_STAGE.saturating_sub(*peak);
        println!(
            "  {stage:<10}: peak {peak:>2}/{MAX_SAMPLED_TEXTURES_PER_STAGE} (headroom: {headroom:>2}) [{owner}]"
        );
    }

    println!();
    println!("=== Semantic Portability Audit (pow / textureLoad / FXC X3059) ===");
    if semantic_findings.is_empty() {
        println!("  [PASS] 0 semantic portability issues detected.");
    } else {
        for f in &semantic_findings {
            eprintln!("  [FAIL] [{}] {}:{}", f.kind, f.file, f.line);
            eprintln!("         {}", f.detail);
        }
        total_errors += semantic_findings.len();
    }

    println!();
    if total_errors == 0 {
        println!(
            "RESULT: PASS (all {} shader modules portable across WGSL, HLSL, SPIR-V, MSL 2.4).",
            specs.len()
        );
        ExitCode::SUCCESS
    } else {
        eprintln!("RESULT: FAIL ({total_errors} portability issue(s) found).");
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audit_wgsl_fxc(source: &str) -> BTreeSet<FindingKey> {
        let composed = ComposedModule {
            name: "test.wgsl".to_string(),
            source: source.to_string(),
            segments: vec![SourceSegment {
                rel_path: "test.wgsl".to_string(),
                start: 0,
                end: source.len(),
            }],
        };
        let module = wgsl::parse_str(source).expect("test WGSL should parse");
        let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
        validator
            .validate(&module)
            .expect("test WGSL should validate");
        let mut findings = BTreeSet::new();
        inspect_fxc_array_limits(&composed, &module, &mut findings);
        findings
    }

    #[test]
    fn fxc_x3059_catches_array_exceeding_65536() {
        let wgsl = r#"
struct OversizedStorage {
    cells: array<vec4f, 65537>,
}
@group(0) @binding(0) var<storage, read> buf: OversizedStorage;

@compute @workgroup_size(1)
fn main() {
    let _v = buf.cells[0];
}
"#;
        let findings = audit_wgsl_fxc(wgsl);
        assert_eq!(findings.len(), 1, "expected 1 X3059 finding: {findings:?}");
        let finding = findings.first().unwrap();
        assert_eq!(finding.kind, "dx12-fxc-x3059");
        assert!(
            finding.detail.contains("65537"),
            "unexpected finding detail: {}",
            finding.detail
        );
    }

    #[test]
    fn fxc_x3059_catches_direct_global_and_uniform_and_nested_oversized_arrays() {
        let wgsl = r#"
struct BadRow {
    cells: array<vec4f, 65537>,
}
struct NestedStorage {
    rows: array<BadRow, 2>,
}
struct OversizedUniform {
    entries: array<vec4f, 65537>,
}
@group(0) @binding(0) var<storage, read> direct_buf: array<vec4f, 65537>;
@group(0) @binding(1) var<storage, read> nested_buf: NestedStorage;
@group(0) @binding(2) var<uniform> big_ubo: OversizedUniform;

@compute @workgroup_size(1)
fn main() {
    let _a = direct_buf[0];
    let _b = nested_buf.rows[0].cells[0];
    let _c = big_ubo.entries[0];
}
"#;
        let findings = audit_wgsl_fxc(wgsl);
        assert_eq!(findings.len(), 3, "expected 3 X3059 findings: {findings:?}");
        assert!(findings.iter().all(|f| f.kind == "dx12-fxc-x3059"));
    }

    #[test]
    fn fxc_x3059_allows_split_row_arrays_and_limit_boundary() {
        let wgsl = r#"
struct Row {
    cells: array<vec4f, 384>,
}
struct Waterfront {
    columns: array<Row, 384>,
    boundary: array<vec4f, 65536>,
}
@group(0) @binding(0) var<storage, read> quay: Waterfront;
@group(0) @binding(1) var<storage, read> runtime_buf: array<vec4f>;

@compute @workgroup_size(1)
fn main() {
    let _a = quay.columns[0].cells[0];
    let _b = quay.boundary[0];
    let _c = runtime_buf[0];
}
"#;
        let findings = audit_wgsl_fxc(wgsl);
        assert!(
            findings.is_empty(),
            "expected split 384x384 Row array, 65536 boundary, and runtime array to pass, got: {findings:?}"
        );
    }
}
