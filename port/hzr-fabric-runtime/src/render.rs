//! Client rendering descriptors used while mods register pipelines, render
//! types and fluid models. These are inert handles; no GPU state is created.
use super::*;
use bindings::class;

const PIPELINE: &str = "com/mojang/renderpearl/api/pipeline/RenderPipeline";
const PIPELINE_BUILDER: &str = "com/mojang/renderpearl/api/pipeline/RenderPipeline$Builder";
const SNIPPET: &str = "com/mojang/renderpearl/api/pipeline/RenderPipeline$Snippet";
const BIND_GROUP: &str = "com/mojang/renderpearl/api/pipeline/BindGroupLayout";
const BIND_GROUP_LAYOUTS: &str = "net/minecraft/client/renderer/BindGroupLayouts";
const VERTEX_FORMAT: &str = "com/mojang/renderpearl/api/vertex/VertexFormat";
const DEFAULT_VERTEX_FORMAT: &str = "com/mojang/blaze3d/vertex/DefaultVertexFormat";
const TOPOLOGY: &str = "com/mojang/renderpearl/api/pipeline/PrimitiveTopology";
const DEPTH_STATE: &str = "com/mojang/renderpearl/api/pipeline/DepthStencilState";
const COMPARE_OP: &str = "com/mojang/renderpearl/api/pipeline/CompareOp";
const COLOR_TARGET: &str = "com/mojang/renderpearl/api/pipeline/ColorTargetState";
const BLEND_FUNCTION: &str = "com/mojang/renderpearl/api/pipeline/BlendFunction";
const OIT_SET: &str = "net/minecraft/client/renderer/oit/OitPipelineSet";
const OIT_BUILDER: &str = "net/minecraft/client/renderer/oit/OitPipelineSet$Builder";
const RENDER_SETUP: &str = "net/minecraft/client/renderer/rendertype/RenderSetup";
const RENDER_SETUP_BUILDER: &str = "net/minecraft/client/renderer/rendertype/RenderSetup$RenderSetupBuilder";
const RENDER_TYPE: &str = "net/minecraft/client/renderer/rendertype/RenderType";
const RENDER_PIPELINES: &str = "net/minecraft/client/renderer/RenderPipelines";
const MATERIAL: &str = "net/minecraft/client/resources/model/sprite/Material";
const FLUID_MODEL: &str = "net/minecraft/client/renderer/block/FluidModel$Unbaked";
const FLUID_RENDERING: &str = "net/fabricmc/fabric/api/client/render/fluid/v1/FluidRenderingRegistry";

pub(super) fn field(vm: &mut Vm, m: &Method) -> Result<Option<Value>> {
    let c = m.owner.as_str();
    let n = m.name.as_str();
    let v = match c {
        BIND_GROUP_LAYOUTS => vm.intern(BIND_GROUP, n)?,
        DEFAULT_VERTEX_FORMAT => vm.intern(VERTEX_FORMAT, n)?,
        TOPOLOGY | COMPARE_OP | BLEND_FUNCTION => vm.intern(c, n)?,
        DEPTH_STATE | COLOR_TARGET => vm.intern(c, n)?,
        RENDER_PIPELINES => {
            let class = class(&m.desc)?;
            vm.intern(class, &format!("{c}.{n}"))?
        }
        _ => return Ok(None),
    };
    Ok(Some(v))
}

pub(super) fn binding(vm: &mut Vm, m: &Method, o: Value, a: &[Value]) -> Result<Option<Value>> {
    let c = m.owner.as_str();
    let n = m.name.as_str();
    let v = match (c, n, a) {
        (PIPELINE, "builder", _) => vm.alloc(PIPELINE_BUILDER)?,
        (PIPELINE_BUILDER, "build", []) => vm.alloc(PIPELINE)?,
        (PIPELINE_BUILDER, "buildSnippet", []) => vm.alloc(SNIPPET)?,
        (PIPELINE_BUILDER, _, _)
            if m.desc.ends_with(")Lcom/mojang/renderpearl/api/pipeline/RenderPipeline$Builder;") =>
        {
            o
        }
        (DEPTH_STATE, "<init>", _) => Void,
        (DEPTH_STATE, "depthTest", []) => vm.intern(COMPARE_OP, "LESS_THAN_OR_EQUAL")?,
        (COLOR_TARGET, "<init>", _) => Void,
        (OIT_SET, "builder", [_, _]) => vm.alloc(OIT_BUILDER)?,
        (OIT_BUILDER, "build", []) => vm.alloc(OIT_SET)?,
        (OIT_BUILDER, _, _)
            if m.desc.ends_with(")Lnet/minecraft/client/renderer/oit/OitPipelineSet$Builder;") =>
        {
            o
        }
        (RENDER_SETUP, "builder", [_]) => vm.alloc(RENDER_SETUP_BUILDER)?,
        (RENDER_SETUP_BUILDER, "createRenderSetup", []) => vm.alloc(RENDER_SETUP)?,
        (RENDER_SETUP_BUILDER, _, _)
            if m.desc.ends_with(")Lnet/minecraft/client/renderer/rendertype/RenderSetup$RenderSetupBuilder;") =>
        {
            o
        }
        (RENDER_TYPE, "create", [_, _]) => vm.alloc(RENDER_TYPE)?,
        (RENDER_PIPELINES, "register", [value]) => *value,
        (MATERIAL, "<init>", _) => {
            if let Some(sprite) = a.first() {
                vm.set(o, "#sprite", *sprite)?;
            }
            Void
        }
        (FLUID_MODEL, "<init>", _) => {
            for (key, value) in ["#still", "#flowing", "#overlay", "#tint"].into_iter().zip(a) {
                vm.set(o, key, *value)?;
            }
            Void
        }
        (FLUID_RENDERING, "register", _) => Void,
        _ => return Ok(None),
    };
    Ok(Some(v))
}
