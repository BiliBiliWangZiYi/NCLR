use hzr_bytecode::mixin::{
    Annotation, AnnotationValue, ClassFile, Code, MixinConfig, transform,
};
use hzr_java_runtime::{Bindings, Classes, Limits, Method, Value::*, Vm};
use std::collections::BTreeMap;

const MIXIN: &str = "org/spongepowered/asm/mixin/Mixin";
const SHADOW: &str = "org/spongepowered/asm/mixin/Shadow";
const ACCESSOR: &str = "org/spongepowered/asm/mixin/gen/Accessor";
const INVOKER: &str = "org/spongepowered/asm/mixin/gen/Invoker";
const INJECT: &str = "org/spongepowered/asm/mixin/injection/Inject";
const REDIRECT: &str = "org/spongepowered/asm/mixin/injection/Redirect";
const AT: &str = "org/spongepowered/asm/mixin/injection/At";
const CALLBACK_INFO: &str = "org/spongepowered/asm/mixin/injection/callback/CallbackInfo";
const CALLBACK_RETURNABLE: &str =
    "org/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable";

fn code(bytes: &[u8], max_stack: u16, max_locals: u16) -> Code {
    Code {
        max_stack,
        max_locals,
        code: bytes.to_vec(),
        handlers: Vec::new(),
        attributes: Vec::new(),
    }
}

fn u2(value: u16) -> [u8; 2] {
    value.to_be_bytes()
}

fn build_target() -> ClassFile {
    let mut target = ClassFile::new("test/Target", "java/lang/Object", 0x0021).unwrap();
    target.add_field(0x0002, "value", "I");
    let object_init = target
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    target.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
    );
    let value_field = target.fieldref("test/Target", "value", "I").unwrap();
    target.add_method(
        0x0001,
        "get",
        "()I",
        Some(code(&[0x2a, 0xb4, u2(value_field)[0], u2(value_field)[1], 0xac], 1, 1)),
    );
    target.add_method(
        0x0001,
        "set",
        "(I)V",
        Some(code(&[0x2a, 0x1b, 0xb5, u2(value_field)[0], u2(value_field)[1], 0xb1], 2, 2)),
    );
    target.add_method(0x0001, "helper", "()I", Some(code(&[0x10, 7, 0xac], 1, 1)));
    let helper = target.methodref("test/Target", "helper", "()I", false).unwrap();
    target.add_method(
        0x0001,
        "run",
        "()I",
        Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0xac], 1, 1)),
    );
    target.add_method(
        0x0001,
        "chain",
        "()I",
        Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0x04, 0x60, 0xac], 2, 1)),
    );
    target.add_method(
        0x0001,
        "tail",
        "()I",
        Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0xac], 1, 1)),
    );
    target.add_method(
        0x0001,
        "branchy",
        "(I)I",
        Some(code(&[0x1b, 0x99, 0x00, 0x06, 0x10, 0x01, 0xac, 0x10, 0x02, 0xac], 1, 2)),
    );
    target.add_method(0x0001, "ping", "()V", Some(code(&[0xb1], 0, 1)));
    target.add_method(0x0001, "sum", "(II)I", Some(code(&[0x1b, 0x1c, 0x60, 0xac], 2, 3)));
    let static_helper = target
        .methodref("test/Target", "staticHelper", "()I", false)
        .unwrap();
    target.add_method(
        0x0009,
        "callStatic",
        "()I",
        Some(code(&[0xb8, u2(static_helper)[0], u2(static_helper)[1], 0xac], 1, 0)),
    );
    target.add_method(0x0009, "staticHelper", "()I", Some(code(&[0x10, 3, 0xac], 1, 0)));
    target
}

fn build_mixin() -> ClassFile {
    let mut mixin = ClassFile::new("test/TargetMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class("Ltest/Target;".into())]),
            ),
        )
        .unwrap();
    mixin.add_field(0x0002, "value", "I");
    mixin
        .annotate_field("value", "I", Annotation::new(SHADOW))
        .unwrap();
    mixin.add_method(0x0401, "getValue", "()I", None);
    mixin
        .annotate_method(
            "getValue",
            "()I",
            Annotation::new(ACCESSOR).value("value", AnnotationValue::String("value".into())),
        )
        .unwrap();
    mixin.add_method(0x0401, "setValue", "(I)V", None);
    mixin
        .annotate_method(
            "setValue",
            "(I)V",
            Annotation::new(ACCESSOR).value("value", AnnotationValue::String("value".into())),
        )
        .unwrap();
    mixin.add_method(0x0401, "callHelper", "()I", None);
    mixin
        .annotate_method(
            "callHelper",
            "()I",
            Annotation::new(INVOKER).value("value", AnnotationValue::String("helper".into())),
        )
        .unwrap();
    mixin.add_method(0x0401, "helper", "()I", None);
    mixin
        .annotate_method("helper", "()I", Annotation::new(SHADOW))
        .unwrap();
    let shadow_helper = mixin
        .methodref("test/TargetMixin", "helper", "()I", false)
        .unwrap();
    mixin.add_method(
        0x0002,
        "useShadow",
        "()I",
        Some(code(&[0x2a, 0xb6, u2(shadow_helper)[0], u2(shadow_helper)[1], 0xac], 1, 1)),
    );
    let mixin_value = mixin.fieldref("test/TargetMixin", "value", "I").unwrap();
    let on_ping_desc = "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;)V";
    mixin.add_method(
        0x0002,
        "onPing",
        on_ping_desc,
        Some(code(&[0x2a, 0x04, 0xb5, u2(mixin_value)[0], u2(mixin_value)[1], 0xb1], 2, 2)),
    );
    mixin
        .annotate_method(
            "onPing",
            on_ping_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("ping".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT).value("value", AnnotationValue::String("HEAD".into())),
                    ),
                ),
        )
        .unwrap();
    let integer_value_of = mixin
        .methodref("java/lang/Integer", "valueOf", "(I)Ljava/lang/Integer;", false)
        .unwrap();
    let set_return = mixin
        .methodref(
            CALLBACK_RETURNABLE,
            "setReturnValue",
            "(Ljava/lang/Object;)V",
            false,
        )
        .unwrap();
    let cancel = mixin
        .methodref(CALLBACK_RETURNABLE, "cancel", "()V", false)
        .unwrap();
    let on_sum_desc = "(IILorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    let mut on_sum = vec![0x2d, 0x1b, 0x1c, 0x60, 0x04, 0x60, 0xb8];
    on_sum.extend_from_slice(&u2(integer_value_of));
    on_sum.push(0xb6);
    on_sum.extend_from_slice(&u2(set_return));
    on_sum.push(0x2d);
    on_sum.push(0xb6);
    on_sum.extend_from_slice(&u2(cancel));
    on_sum.push(0xb1);
    mixin.add_method(0x0002, "onSum", on_sum_desc, Some(code(&on_sum, 4, 4)));
    mixin
        .annotate_method(
            "onSum",
            on_sum_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("sum".into()))
                .value("cancellable", AnnotationValue::Boolean(true))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("RETURN".into())),
                    ),
                ),
        )
        .unwrap();
    let callback_cancel = mixin
        .methodref(CALLBACK_RETURNABLE, "cancel", "()V", false)
        .unwrap();
    let on_chain_desc =
        "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    let mut on_chain = vec![0x2b, 0xb6];
    on_chain.extend_from_slice(&u2(callback_cancel));
    on_chain.push(0xb1);
    mixin.add_method(0x0002, "onChain", on_chain_desc, Some(code(&on_chain, 1, 2)));
    mixin
        .annotate_method(
            "onChain",
            on_chain_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("chain".into()))
                .value("cancellable", AnnotationValue::Boolean(true))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("INVOKE".into()))
                            .value(
                                "target",
                                AnnotationValue::String("Ltest/Target;helper()I".into()),
                            ),
                    ),
                ),
        )
        .unwrap();
    let on_tail_desc =
        "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    let mut on_tail = vec![0x2b, 0x10, 77, 0xb8];
    on_tail.extend_from_slice(&u2(integer_value_of));
    on_tail.push(0xb6);
    on_tail.extend_from_slice(&u2(set_return));
    on_tail.push(0x2b);
    on_tail.push(0xb6);
    on_tail.extend_from_slice(&u2(cancel));
    on_tail.push(0xb1);
    mixin.add_method(0x0002, "onTail", on_tail_desc, Some(code(&on_tail, 3, 2)));
    mixin
        .annotate_method(
            "onTail",
            on_tail_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("tail".into()))
                .value("cancellable", AnnotationValue::Boolean(true))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("TAIL".into())),
                    ),
                ),
        )
        .unwrap();
    let on_branchy_desc =
        "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    mixin.add_method(0x0002, "onBranchy", on_branchy_desc, Some(code(&[0xb1], 0, 2)));
    mixin
        .annotate_method(
            "onBranchy",
            on_branchy_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("branchy".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("HEAD".into())),
                    ),
                ),
        )
        .unwrap();
    let redirect_desc = "(Ltest/Target;)I";
    mixin.add_method(
        0x0002,
        "redirectHelper",
        redirect_desc,
        Some(code(&[0x10, 42, 0xac], 1, 2)),
    );
    mixin
        .annotate_method(
            "redirectHelper",
            redirect_desc,
            Annotation::new(REDIRECT)
                .value("method", AnnotationValue::String("run".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("INVOKE".into()))
                            .value(
                                "target",
                                AnnotationValue::String("Ltest/Target;helper()I".into()),
                            ),
                    ),
                ),
        )
        .unwrap();
    mixin.add_method(0x000a, "redirectStatic", "()I", Some(code(&[0x10, 99, 0xac], 1, 0)));
    mixin
        .annotate_method(
            "redirectStatic",
            "()I",
            Annotation::new(REDIRECT)
                .value("method", AnnotationValue::String("callStatic".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(
                        Annotation::new(AT)
                            .value("value", AnnotationValue::String("INVOKE".into()))
                            .value(
                                "target",
                                AnnotationValue::String("Ltest/Target;staticHelper()I".into()),
                            ),
                    ),
                ),
        )
        .unwrap();
    mixin
}

struct Host;

impl Bindings for Host {
    fn call(
        &mut self,
        vm: &mut Vm,
        m: &Method,
        receiver: Option<hzr_java_runtime::Value>,
        args: &[hzr_java_runtime::Value],
    ) -> hzr_java_runtime::Result<Option<hzr_java_runtime::Value>> {
        let owner = m.owner.as_str();
        let o = receiver.unwrap_or(Null);
        match (owner, m.name.as_str(), args) {
            (CALLBACK_INFO | CALLBACK_RETURNABLE, "<init>", [_, _]) => {
                vm.set(o, "cancelled", I(0))?;
                vm.set(o, "returnValue", Null)?;
                Ok(Some(Void))
            }
            (CALLBACK_RETURNABLE, "<init>", [_, _, value]) => {
                vm.set(o, "cancelled", I(0))?;
                vm.set(o, "returnValue", *value)?;
                Ok(Some(Void))
            }
            (CALLBACK_INFO | CALLBACK_RETURNABLE, "cancel", []) => {
                vm.set(o, "cancelled", I(1))?;
                Ok(Some(Void))
            }
            (CALLBACK_INFO | CALLBACK_RETURNABLE, "isCancelled", []) => {
                let cancelled = vm.obj(o)?.get("cancelled").map_or(0, |v| v.int().unwrap_or(0));
                Ok(Some(I(cancelled)))
            }
            (CALLBACK_RETURNABLE, "setReturnValue", [value]) => {
                vm.set(o, "cancelled", I(1))?;
                vm.set(o, "returnValue", *value)?;
                Ok(Some(Void))
            }
            (CALLBACK_RETURNABLE, "getReturnValue", []) => {
                Ok(Some(vm.obj(o)?.get("returnValue").unwrap_or(Null)))
            }
            ("test/OverlayTarget", "hostOnly", []) => Ok(Some(I(99))),
            _ => Ok(None),
        }
    }
}

#[test]
fn transformed_mixin_methods_execute() {
    let mut classes = BTreeMap::new();
    classes.insert("test/Target".into(), build_target().to_bytes().unwrap());
    classes.insert("test/TargetMixin".into(), build_mixin().to_bytes().unwrap());
    let config = MixinConfig {
        name: "test.mixins.json".into(),
        priority: 1000,
        package: "test".into(),
        mixins: vec!["test/TargetMixin".into()],
        client: Vec::new(),
        server: Vec::new(),
    };
    let report = transform(&mut classes, &[config]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);

    let mut pool = Classes::default();
    for bytes in classes.values() {
        pool.insert(bytes).unwrap();
    }
    let mut vm = Vm::new(pool, Limits::default());
    let mut host = Host;
    let obj = vm.construct(&mut host, "test/Target", "()V", &[]).unwrap();
    vm.call(
        &mut host,
        obj,
        &Method::new("test/Target", "setValue", "(I)V"),
        &[I(5)],
    )
    .unwrap();
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Target", "getValue", "()I"), &[])
            .unwrap(),
        I(5)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Target", "callHelper", "()I"), &[])
            .unwrap(),
        I(7)
    );
    assert_eq!(
        vm.call(
            &mut host,
            obj,
            &Method::new("test/Target", "nclr$mixin$TargetMixin$useShadow", "()I"),
            &[]
        )
        .unwrap(),
        I(7)
    );
    vm.call(&mut host, obj, &Method::new("test/Target", "ping", "()V"), &[])
        .unwrap();
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Target", "getValue", "()I"), &[])
            .unwrap(),
        I(1)
    );
    assert_eq!(
        vm.call(
            &mut host,
            obj,
            &Method::new("test/Target", "sum", "(II)I"),
            &[I(2), I(3)]
        )
        .unwrap(),
        I(6)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Target", "branchy", "(I)I"), &[I(1)])
            .unwrap(),
        I(1)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Target", "branchy", "(I)I"), &[I(0)])
            .unwrap(),
        I(2)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Target", "chain", "()I"), &[])
            .unwrap(),
        I(0)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Target", "tail", "()I"), &[])
            .unwrap(),
        I(77)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Target", "run", "()I"), &[])
            .unwrap(),
        I(42)
    );
    assert_eq!(
        vm.call_static(
            &mut host,
            &Method::new("test/Target", "callStatic", "()I"),
            &[]
        )
        .unwrap(),
        I(99)
    );
}

fn add_lvt(
    class: &mut ClassFile,
    method_name: &str,
    descriptor: &str,
    entries: &[(&str, &str, u16, u16, u16)],
) {
    let mut data = Vec::new();
    data.extend_from_slice(&(entries.len() as u16).to_be_bytes());
    for (name, desc, slot, start, length) in entries {
        let name_index = class.utf8_index(name).unwrap();
        let desc_index = class.utf8_index(desc).unwrap();
        data.extend_from_slice(&start.to_be_bytes());
        data.extend_from_slice(&length.to_be_bytes());
        data.extend_from_slice(&name_index.to_be_bytes());
        data.extend_from_slice(&desc_index.to_be_bytes());
        data.extend_from_slice(&slot.to_be_bytes());
    }
    let method = class
        .methods
        .iter_mut()
        .find(|m| m.name == method_name && m.descriptor == descriptor)
        .unwrap();
    method
        .code
        .as_mut()
        .unwrap()
        .attributes
        .push(hzr_bytecode::mixin::Attribute {
            name: "LocalVariableTable".into(),
            data,
        });
}

fn at(value: &str, target: Option<&str>) -> Annotation {
    let mut annotation = Annotation::new(AT).value("value", AnnotationValue::String(value.into()));
    if let Some(target) = target {
        annotation = annotation.value("target", AnnotationValue::String(target.into()));
    }
    annotation
}

fn build_modify_target() -> ClassFile {
    let mut target = ClassFile::new("test/ModifyTarget", "java/lang/Object", 0x0021).unwrap();
    target.add_field(0x0002, "value", "I");
    let object_init = target
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    target.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
    );
    target.add_method(0x0001, "overwriteMe", "()I", Some(code(&[0x04, 0xac], 1, 1)));
    target.add_method(0x0001, "addOne", "(I)I", Some(code(&[0x1b, 0xac], 1, 2)));
    target.add_method(
        0x0001,
        "localStore",
        "()I",
        Some(code(&[0x10, 5, 0x3c, 0x1b, 0xac], 1, 2)),
    );
    add_lvt(&mut target, "localStore", "()I", &[("x", "I", 1, 2, 3)]);
    target.add_method(0x0001, "ret", "()I", Some(code(&[0x10, 7, 0xac], 1, 1)));
    let helper = target
        .methodref("test/ModifyTarget", "helper", "()I", false)
        .unwrap();
    target.add_method(
        0x0001,
        "expr",
        "()I",
        Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0xac], 1, 1)),
    );
    target.add_method(0x0001, "helper", "()I", Some(code(&[0x07, 0xac], 1, 1)));
    target.add_field(0x0009, "CONST", "I");
    let const_field = target
        .fieldref("test/ModifyTarget", "CONST", "I")
        .unwrap();
    target.add_method(
        0x0009,
        "fieldExpr",
        "()I",
        Some(code(&[0xb2, u2(const_field)[0], u2(const_field)[1], 0xac], 1, 0)),
    );
    target.add_method(
        0x0008,
        "<clinit>",
        "()V",
        Some(code(&[0x10, 9, 0xb3, u2(const_field)[0], u2(const_field)[1], 0xb1], 1, 0)),
    );
    target
}

fn build_modify_mixin() -> ClassFile {
    let mut mixin = ClassFile::new("test/ModifyMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class("Ltest/ModifyTarget;".into())]),
            ),
        )
        .unwrap();
    mixin.add_method(0x0002, "overwriteMe", "()I", Some(code(&[0x10, 100, 0xac], 1, 1)));
    mixin
        .annotate_method("overwriteMe", "()I", Annotation::new("org/spongepowered/asm/mixin/Overwrite"))
        .unwrap();
    mixin.add_method(0x0002, "modifyAdd", "(I)I", Some(code(&[0x1b, 0x04, 0x60, 0xac], 2, 2)));
    mixin
        .annotate_method(
            "modifyAdd",
            "(I)I",
            Annotation::new("org/spongepowered/asm/mixin/injection/ModifyVariable")
                .value("method", AnnotationValue::String("addOne".into()))
                .value("at", AnnotationValue::Annotation(at("HEAD", None)))
                .value("argsOnly", AnnotationValue::Boolean(true)),
        )
        .unwrap();
    mixin.add_method(0x0002, "doubleLocal", "(I)I", Some(code(&[0x1b, 0x05, 0x68, 0xac], 2, 2)));
    mixin
        .annotate_method(
            "doubleLocal",
            "(I)I",
            Annotation::new("org/spongepowered/asm/mixin/injection/ModifyVariable")
                .value("method", AnnotationValue::String("localStore".into()))
                .value("at", AnnotationValue::Annotation(at("STORE", None)))
                .value("ordinal", AnnotationValue::Int(0)),
        )
        .unwrap();
    mixin.add_method(0x0002, "incReturn", "(I)I", Some(code(&[0x1b, 0x04, 0x60, 0xac], 2, 2)));
    mixin
        .annotate_method(
            "incReturn",
            "(I)I",
            Annotation::new("com/llamalad7/mixinextras/injector/ModifyReturnValue")
                .value("method", AnnotationValue::String("ret".into()))
                .value("at", AnnotationValue::Annotation(at("RETURN", None))),
        )
        .unwrap();
    mixin.add_method(0x0002, "doubleExpr", "(I)I", Some(code(&[0x1b, 0x05, 0x68, 0xac], 2, 2)));
    mixin
        .annotate_method(
            "doubleExpr",
            "(I)I",
            Annotation::new("com/llamalad7/mixinextras/injector/ModifyExpressionValue")
                .value("method", AnnotationValue::String("expr".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(at(
                        "INVOKE",
                        Some("Ltest/ModifyTarget;helper()I"),
                    )),
                ),
        )
        .unwrap();
    mixin.add_method(0x000a, "incField", "(I)I", Some(code(&[0x1a, 0x04, 0x60, 0xac], 2, 1)));
    mixin
        .annotate_method(
            "incField",
            "(I)I",
            Annotation::new("com/llamalad7/mixinextras/injector/ModifyExpressionValue")
                .value("method", AnnotationValue::String("fieldExpr".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(at(
                        "FIELD",
                        Some("Ltest/ModifyTarget;CONST:I"),
                    )),
                ),
        )
        .unwrap();
    mixin.add_field(0x000a, "extra", "I");
    let extra_field = mixin.fieldref("test/ModifyMixin", "extra", "I").unwrap();
    mixin.add_method(
        0x0008,
        "<clinit>",
        "()V",
        Some(code(&[0x10, 42, 0xb3, u2(extra_field)[0], u2(extra_field)[1], 0xb1], 1, 0)),
    );
    mixin.add_method(
        0x0002,
        "getExtra",
        "()I",
        Some(code(&[0xb2, u2(extra_field)[0], u2(extra_field)[1], 0xac], 1, 1)),
    );
    mixin
}

#[test]
fn overwrite_modify_variable_return_expression_and_clinit_execute() {
    let mut classes = BTreeMap::new();
    classes.insert("test/ModifyTarget".into(), build_modify_target().to_bytes().unwrap());
    classes.insert("test/ModifyMixin".into(), build_modify_mixin().to_bytes().unwrap());
    let config = MixinConfig {
        name: "test.mixins.json".into(),
        priority: 1000,
        package: "test".into(),
        mixins: vec!["test/ModifyMixin".into()],
        client: Vec::new(),
        server: Vec::new(),
    };
    let report = transform(&mut classes, &[config]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    let mut pool = Classes::default();
    for bytes in classes.values() {
        pool.insert(bytes).unwrap();
    }
    let mut vm = Vm::new(pool, Limits::default());
    let mut host = Host;
    let obj = vm.construct(&mut host, "test/ModifyTarget", "()V", &[]).unwrap();
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ModifyTarget", "overwriteMe", "()I"), &[])
            .unwrap(),
        I(100)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ModifyTarget", "addOne", "(I)I"), &[I(1)])
            .unwrap(),
        I(2)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ModifyTarget", "localStore", "()I"), &[])
            .unwrap(),
        I(10)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ModifyTarget", "ret", "()I"), &[])
            .unwrap(),
        I(8)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ModifyTarget", "expr", "()I"), &[])
            .unwrap(),
        I(8)
    );
    assert_eq!(
        vm.call_static(&mut host, &Method::new("test/ModifyTarget", "fieldExpr", "()I"), &[])
            .unwrap(),
        I(10)
    );
    assert_eq!(
        vm.call(
            &mut host,
            obj,
            &Method::new("test/ModifyTarget", "nclr$mixin$ModifyMixin$getExtra", "()I"),
            &[]
        )
        .unwrap(),
        I(42)
    );
}

fn encode_annotation_value(
    class: &mut ClassFile,
    out: &mut Vec<u8>,
    value: &AnnotationValue,
) {
    match value {
        AnnotationValue::String(text) => {
            out.push(b's');
            let index = class.utf8_index(text).unwrap();
            out.extend_from_slice(&index.to_be_bytes());
        }
        AnnotationValue::Class(desc) => {
            out.push(b'c');
            let index = class.utf8_index(desc).unwrap();
            out.extend_from_slice(&index.to_be_bytes());
        }
        AnnotationValue::Enum(kind, name) => {
            out.push(b'e');
            let kind_index = class.utf8_index(&format!("L{kind};")).unwrap();
            let name_index = class.utf8_index(name).unwrap();
            out.extend_from_slice(&kind_index.to_be_bytes());
            out.extend_from_slice(&name_index.to_be_bytes());
        }
        AnnotationValue::Int(value) => {
            out.push(b'I');
            let index = class.integer(*value).unwrap();
            out.extend_from_slice(&index.to_be_bytes());
        }
        AnnotationValue::Long(value) => {
            out.push(b'J');
            let index = class.long(*value).unwrap();
            out.extend_from_slice(&index.to_be_bytes());
        }
        AnnotationValue::Float(value) => {
            out.push(b'F');
            let index = class.float(*value).unwrap();
            out.extend_from_slice(&index.to_be_bytes());
        }
        AnnotationValue::Double(value) => {
            out.push(b'D');
            let index = class.double(*value).unwrap();
            out.extend_from_slice(&index.to_be_bytes());
        }
        AnnotationValue::Boolean(value) => {
            out.push(b'Z');
            let index = class.integer(i32::from(*value)).unwrap();
            out.extend_from_slice(&index.to_be_bytes());
        }
        AnnotationValue::Array(values) => {
            out.push(b'[');
            out.extend_from_slice(&(values.len() as u16).to_be_bytes());
            for value in values {
                encode_annotation_value(class, out, value);
            }
        }
        AnnotationValue::Annotation(annotation) => {
            out.push(b'@');
            encode_annotation(class, out, annotation);
        }
    }
}

fn encode_annotation(class: &mut ClassFile, out: &mut Vec<u8>, annotation: &Annotation) {
    let kind = class.utf8_index(&format!("L{};", annotation.kind)).unwrap();
    out.extend_from_slice(&kind.to_be_bytes());
    out.extend_from_slice(&(annotation.values.len() as u16).to_be_bytes());
    for (key, value) in &annotation.values {
        let key_index = class.utf8_index(key).unwrap();
        out.extend_from_slice(&key_index.to_be_bytes());
        encode_annotation_value(class, out, value);
    }
}

fn add_param_annotation(
    class: &mut ClassFile,
    method_name: &str,
    descriptor: &str,
    param_index: usize,
    annotation: &Annotation,
) {
    let count = parse_param_count(descriptor);
    let mut data = Vec::new();
    data.push(count as u8);
    for index in 0..count {
        if index == param_index {
            data.extend_from_slice(&1u16.to_be_bytes());
            encode_annotation(class, &mut data, annotation);
        } else {
            data.extend_from_slice(&0u16.to_be_bytes());
        }
    }
    let method = class
        .methods
        .iter_mut()
        .find(|m| m.name == method_name && m.descriptor == descriptor)
        .unwrap();
    method.attributes.push(hzr_bytecode::mixin::Attribute {
        name: "RuntimeInvisibleParameterAnnotations".into(),
        data,
    });
}

fn parse_param_count(descriptor: &str) -> usize {
    let mut rest = descriptor.strip_prefix('(').unwrap();
    let mut count = 0;
    while !rest.starts_with(')') {
        count += 1;
        while rest.starts_with('[') {
            rest = &rest[1..];
        }
        if rest.starts_with('L') {
            rest = &rest[rest.find(';').unwrap() + 1..];
        } else {
            rest = &rest[1..];
        }
    }
    count
}

fn build_extra_target() -> ClassFile {
    let mut target = ClassFile::new("test/ExtraTarget", "java/lang/Object", 0x0021).unwrap();
    target.add_field(0x0002, "value", "I");
    target.add_field(0x0002, "hits", "I");
    target.add_field(0x0009, "CONST", "I");
    let object_init = target
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    let value_field = target.fieldref("test/ExtraTarget", "value", "I").unwrap();
    target.add_method(
        0x0001,
        "<init>",
        "(I)V",
        Some(code(
            &[
                0x2a,
                0xb7,
                u2(object_init)[0],
                u2(object_init)[1],
                0x2a,
                0x1b,
                0xb5,
                u2(value_field)[0],
                u2(value_field)[1],
                0xb1,
            ],
            2,
            2,
        )),
    );
    let helper = target
        .methodref("test/ExtraTarget", "helper", "()I", false)
        .unwrap();
    target.add_method(0x0001, "helper", "()I", Some(code(&[0x07, 0xac], 1, 1)));
    target.add_method(
        0x0001,
        "wrapOp",
        "()I",
        Some(code(&[0x2a, 0xb6, u2(helper)[0], u2(helper)[1], 0xac], 1, 1)),
    );
    target.add_method(0x0001, "wrapped", "()I", Some(code(&[0x08, 0xac], 1, 1)));
    let static_sum = target
        .methodref("test/ExtraTarget", "staticSum", "(II)I", false)
        .unwrap();
    target.add_method(
        0x0009,
        "staticSum",
        "(II)I",
        Some(code(&[0x1a, 0x1b, 0x60, 0xac], 2, 2)),
    );
    target.add_method(
        0x0001,
        "modifyArg",
        "()I",
        Some(code(
            &[
                0x05,
                0x06,
                0xb8,
                u2(static_sum)[0],
                u2(static_sum)[1],
                0xac,
            ],
            2,
            1,
        )),
    );
    let const_field = target
        .fieldref("test/ExtraTarget", "CONST", "I")
        .unwrap();
    target.add_method(
        0x0001,
        "fieldRedirect",
        "()I",
        Some(code(&[0xb2, u2(const_field)[0], u2(const_field)[1], 0xac], 1, 1)),
    );
    target.add_method(0x0001, "localCapture", "(II)I", Some(code(&[0x1b, 0xac], 1, 3)));
    target.add_method(0x0001, "overloaded", "(I)I", Some(code(&[0x1b, 0xac], 1, 2)));
    target.add_method(
        0x0001,
        "overloaded",
        "(II)I",
        Some(code(&[0x1b, 0x1c, 0x60, 0xac], 2, 3)),
    );
    target.add_method(
        0x0001,
        "getValue",
        "()I",
        Some(code(&[0x2a, 0xb4, u2(value_field)[0], u2(value_field)[1], 0xac], 1, 1)),
    );
    let hits_field = target.fieldref("test/ExtraTarget", "hits", "I").unwrap();
    target.add_method(
        0x0001,
        "getHits",
        "()I",
        Some(code(&[0x2a, 0xb4, u2(hits_field)[0], u2(hits_field)[1], 0xac], 1, 1)),
    );
    target.add_method(
        0x0008,
        "<clinit>",
        "()V",
        Some(code(&[0x10, 9, 0xb3, u2(const_field)[0], u2(const_field)[1], 0xb1], 1, 0)),
    );
    target
}

fn build_extra_mixin() -> ClassFile {
    let mut mixin = ClassFile::new("test/ExtraMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class("Ltest/ExtraTarget;".into())]),
            ),
        )
        .unwrap();
    mixin.add_field(0x0002, "value", "I");
    mixin.annotate_field("value", "I", Annotation::new(SHADOW)).unwrap();
    mixin.add_field(0x0002, "hits", "I");
    mixin.annotate_field("hits", "I", Annotation::new(SHADOW)).unwrap();
    mixin.add_field(0x0002, "initialized", "I");
    mixin.add_field(0x001a, "constant", "I");
    let constant_index = mixin.integer(55).unwrap();
    mixin
        .fields
        .iter_mut()
        .find(|f| f.name == "constant")
        .unwrap()
        .attributes
        .push(hzr_bytecode::mixin::Attribute {
            name: "ConstantValue".into(),
            data: constant_index.to_be_bytes().to_vec(),
        });
    let object_init = mixin
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    let mixin_initialized = mixin.fieldref("test/ExtraMixin", "initialized", "I").unwrap();
    let mixin_constant = mixin.fieldref("test/ExtraMixin", "constant", "I").unwrap();
    mixin.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(
            &[
                0x2a,
                0xb7,
                u2(object_init)[0],
                u2(object_init)[1],
                0x2a,
                0x10,
                33,
                0xb5,
                u2(mixin_initialized)[0],
                u2(mixin_initialized)[1],
                0xb1,
            ],
            2,
            1,
        )),
    );
    mixin.add_method(
        0x0002,
        "getInitialized",
        "()I",
        Some(code(
            &[0x2a, 0xb4, u2(mixin_initialized)[0], u2(mixin_initialized)[1], 0xac],
            1,
            1,
        )),
    );
    mixin.add_method(
        0x000a,
        "getConstant",
        "()I",
        Some(code(
            &[0xb2, u2(mixin_constant)[0], u2(mixin_constant)[1], 0xac],
            1,
            0,
        )),
    );
    let mixin_value = mixin.fieldref("test/ExtraMixin", "value", "I").unwrap();
    let mixin_hits = mixin.fieldref("test/ExtraMixin", "hits", "I").unwrap();
    let operation_call = mixin
        .methodref(
            "com/llamalad7/mixinextras/injector/wrapoperation/Operation",
            "call",
            "([Ljava/lang/Object;)Ljava/lang/Object;",
            true,
        )
        .unwrap();
    let object_class = mixin.class("java/lang/Object").unwrap();
    let integer_class = mixin.class("java/lang/Integer").unwrap();
    let integer_value = mixin
        .methodref("java/lang/Integer", "intValue", "()I", false)
        .unwrap();
    let wrap_op_desc = "(Ltest/ExtraTarget;Lcom/llamalad7/mixinextras/injector/wrapoperation/Operation;)I";
    let mut wrap_op = vec![
        0x2c, // aload_2 operation
        0x04, // iconst_1
        0xbd, // anewarray
    ];
    wrap_op.extend_from_slice(&u2(object_class));
    wrap_op.extend_from_slice(&[
        0x59, // dup
        0x03, // iconst_0
        0x2b, // aload_1 receiver
        0x53, // aastore
        0xb9, // invokeinterface
    ]);
    wrap_op.extend_from_slice(&u2(operation_call));
    wrap_op.extend_from_slice(&[0x02, 0x00]); // count 2, 0
    wrap_op.extend_from_slice(&[0xc0]); // checkcast
    wrap_op.extend_from_slice(&u2(integer_class));
    wrap_op.extend_from_slice(&[0xb6]);
    wrap_op.extend_from_slice(&u2(integer_value));
    wrap_op.extend_from_slice(&[0x10, 10, 0x60, 0xac]);
    mixin.add_method(0x0002, "wrapHelper", wrap_op_desc, Some(code(&wrap_op, 5, 3)));
    mixin
        .annotate_method(
            "wrapHelper",
            wrap_op_desc,
            Annotation::new("com/llamalad7/mixinextras/injector/wrapoperation/WrapOperation")
                .value("method", AnnotationValue::String("wrapOp".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(at("INVOKE", Some("Ltest/ExtraTarget;helper()I"))),
                ),
        )
        .unwrap();
    let wrap_method_desc =
        "(Lcom/llamalad7/mixinextras/injector/wrapoperation/Operation;)I";
    let mut wrap_method = vec![0x2b, 0x03, 0xbd];
    wrap_method.extend_from_slice(&u2(object_class));
    wrap_method.extend_from_slice(&[0xb9]);
    wrap_method.extend_from_slice(&u2(operation_call));
    wrap_method.extend_from_slice(&[0x02, 0x00, 0xc0]);
    wrap_method.extend_from_slice(&u2(integer_class));
    wrap_method.extend_from_slice(&[0xb6]);
    wrap_method.extend_from_slice(&u2(integer_value));
    wrap_method.extend_from_slice(&[0x10, 20, 0x60, 0xac]);
    mixin.add_method(0x0002, "wrapWrapped", wrap_method_desc, Some(code(&wrap_method, 2, 2)));
    mixin
        .annotate_method(
            "wrapWrapped",
            wrap_method_desc,
            Annotation::new("com/llamalad7/mixinextras/injector/wrapmethod/WrapMethod")
                .value("method", AnnotationValue::String("wrapped".into())),
        )
        .unwrap();
    mixin.add_method(0x000a, "modifyArg", "(I)I", Some(code(&[0x1a, 0x10, 10, 0x60, 0xac], 2, 1)));
    mixin
        .annotate_method(
            "modifyArg",
            "(I)I",
            Annotation::new("org/spongepowered/asm/mixin/injection/ModifyArg")
                .value("method", AnnotationValue::String("modifyArg".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(at(
                        "INVOKE",
                        Some("Ltest/ExtraTarget;staticSum(II)I"),
                    )),
                )
                .value("index", AnnotationValue::Int(0)),
        )
        .unwrap();
    mixin.add_method(0x0002, "redirectField", "()I", Some(code(&[0x10, 77, 0xac], 1, 1)));
    mixin
        .annotate_method(
            "redirectField",
            "()I",
            Annotation::new(REDIRECT)
                .value("method", AnnotationValue::String("fieldRedirect".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(at(
                        "FIELD",
                        Some("Ltest/ExtraTarget;CONST:I"),
                    )),
                ),
        )
        .unwrap();
    let on_init_desc =
        "(ILorg/spongepowered/asm/mixin/injection/callback/CallbackInfo;)V";
    let mut on_init = vec![0x2a, 0x1b, 0x10, 10, 0x60, 0xb5];
    on_init.extend_from_slice(&u2(mixin_value));
    on_init.push(0xb1);
    mixin.add_method(0x0002, "onInit", on_init_desc, Some(code(&on_init, 3, 3)));
    mixin
        .annotate_method(
            "onInit",
            on_init_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("<init>".into()))
                .value("at", AnnotationValue::Annotation(at("RETURN", None))),
        )
        .unwrap();
    let local_capture_desc = "(II)I";
    mixin.add_method(
        0x0002,
        "localCapture",
        local_capture_desc,
        Some(code(&[0x1b, 0x1c, 0x60, 0xac], 2, 3)),
    );
    mixin
        .annotate_method(
            "localCapture",
            local_capture_desc,
            Annotation::new("org/spongepowered/asm/mixin/injection/ModifyVariable")
                .value("method", AnnotationValue::String("localCapture".into()))
                .value("at", AnnotationValue::Annotation(at("HEAD", None)))
                .value("argsOnly", AnnotationValue::Boolean(true))
                .value("ordinal", AnnotationValue::Int(0)),
        )
        .unwrap();
    add_param_annotation(
        &mut mixin,
        "localCapture",
        local_capture_desc,
        1,
        &Annotation::new("com/llamalad7/mixinextras/sugar/Local")
            .value("argsOnly", AnnotationValue::Boolean(true))
            .value("ordinal", AnnotationValue::Int(1)),
    );
    let count_desc =
        "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V";
    let mut count = vec![0x2a, 0x59, 0xb4];
    count.extend_from_slice(&u2(mixin_hits));
    count.extend_from_slice(&[0x04, 0x60, 0xb5]);
    count.extend_from_slice(&u2(mixin_hits));
    count.push(0xb1);
    mixin.add_method(0x0002, "countOverload", count_desc, Some(code(&count, 3, 2)));
    mixin
        .annotate_method(
            "countOverload",
            count_desc,
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("Ltest/ExtraTarget;overloaded*".into()))
                .value("at", AnnotationValue::Annotation(at("HEAD", None))),
        )
        .unwrap();
    mixin
}

#[test]
fn mixinextras_wrap_modify_arg_redirect_constructor_local_and_selectors_execute() {
    let mut classes = BTreeMap::new();
    classes.insert("test/ExtraTarget".into(), build_extra_target().to_bytes().unwrap());
    classes.insert("test/ExtraMixin".into(), build_extra_mixin().to_bytes().unwrap());
    let config = MixinConfig {
        name: "test.mixins.json".into(),
        priority: 1000,
        package: "test".into(),
        mixins: vec!["test/ExtraMixin".into()],
        client: Vec::new(),
        server: Vec::new(),
    };
    let report = transform(&mut classes, &[config]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    let mut pool = Classes::default();
    for bytes in classes.values() {
        pool.insert(bytes).unwrap();
    }
    let mut vm = Vm::new(pool, Limits::default());
    let mut host = Host;
    let obj = vm.construct(&mut host, "test/ExtraTarget", "(I)V", &[I(5)]).unwrap();
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ExtraTarget", "getValue", "()I"), &[])
            .unwrap(),
        I(15)
    );
    assert_eq!(
        vm.call(
            &mut host,
            obj,
            &Method::new("test/ExtraTarget", "nclr$mixin$ExtraMixin$getInitialized", "()I"),
            &[]
        )
        .unwrap(),
        I(33)
    );
    assert_eq!(
        vm.call_static(
            &mut host,
            &Method::new("test/ExtraTarget", "nclr$mixin$ExtraMixin$getConstant", "()I"),
            &[]
        )
        .unwrap(),
        I(55)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ExtraTarget", "wrapOp", "()I"), &[])
            .unwrap(),
        I(14)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ExtraTarget", "wrapped", "()I"), &[])
            .unwrap(),
        I(25)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ExtraTarget", "modifyArg", "()I"), &[])
            .unwrap(),
        I(15)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ExtraTarget", "fieldRedirect", "()I"), &[])
            .unwrap(),
        I(77)
    );
    assert_eq!(
        vm.call(
            &mut host,
            obj,
            &Method::new("test/ExtraTarget", "localCapture", "(II)I"),
            &[I(2), I(3)]
        )
        .unwrap(),
        I(5)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ExtraTarget", "overloaded", "(I)I"), &[I(1)])
            .unwrap(),
        I(1)
    );
    assert_eq!(
        vm.call(
            &mut host,
            obj,
            &Method::new("test/ExtraTarget", "overloaded", "(II)I"),
            &[I(1), I(2)]
        )
        .unwrap(),
        I(3)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/ExtraTarget", "getHits", "()I"), &[])
            .unwrap(),
        I(2)
    );
}

fn build_inherited_classes() -> (ClassFile, ClassFile, ClassFile) {
    let mut base = ClassFile::new("test/Base", "java/lang/Object", 0x0021).unwrap();
    base.add_field(0x0002, "baseValue", "I");
    let object_init = base
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    let base_field = base.fieldref("test/Base", "baseValue", "I").unwrap();
    base.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(
            &[
                0x2a,
                0xb7,
                u2(object_init)[0],
                u2(object_init)[1],
                0x2a,
                0x10,
                7,
                0xb5,
                u2(base_field)[0],
                u2(base_field)[1],
                0xb1,
            ],
            2,
            1,
        )),
    );
    base.add_method(0x0002, "baseMethod", "()I", Some(code(&[0x10, 8, 0xac], 1, 1)));
    let mut child = ClassFile::new("test/Child", "test/Base", 0x0021).unwrap();
    let base_init = child
        .methodref("test/Base", "<init>", "()V", false)
        .unwrap();
    child.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(base_init)[0], u2(base_init)[1], 0xb1], 1, 1)),
    );
    child.add_method(0x0001, "childMethod", "()I", Some(code(&[0x10, 9, 0xac], 1, 1)));
    let mut mixin = ClassFile::new("test/ChildMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class("Ltest/Child;".into())]),
            ),
        )
        .unwrap();
    mixin.add_field(0x0002, "baseValue", "I");
    mixin.annotate_field("baseValue", "I", Annotation::new(SHADOW)).unwrap();
    mixin.add_method(0x0401, "getBaseValue", "()I", None);
    mixin
        .annotate_method(
            "getBaseValue",
            "()I",
            Annotation::new(ACCESSOR).value("value", AnnotationValue::String("baseValue".into())),
        )
        .unwrap();
    mixin.add_method(0x0401, "setBaseValue", "(I)V", None);
    mixin
        .annotate_method(
            "setBaseValue",
            "(I)V",
            Annotation::new(ACCESSOR).value("value", AnnotationValue::String("baseValue".into())),
        )
        .unwrap();
    mixin.add_method(0x0401, "callBase", "()I", None);
    mixin
        .annotate_method(
            "callBase",
            "()I",
            Annotation::new(INVOKER).value("value", AnnotationValue::String("baseMethod".into())),
        )
        .unwrap();
    mixin.add_method(0x0401, "baseMethod", "()I", None);
    mixin.annotate_method("baseMethod", "()I", Annotation::new(SHADOW)).unwrap();
    let shadow_method = mixin
        .methodref("test/ChildMixin", "baseMethod", "()I", false)
        .unwrap();
    let shadow_field = mixin.fieldref("test/ChildMixin", "baseValue", "I").unwrap();
    mixin.add_method(
        0x0002,
        "useInherited",
        "()I",
        Some(code(
            &[
                0x2a,
                0xb6,
                u2(shadow_method)[0],
                u2(shadow_method)[1],
                0x2a,
                0xb4,
                u2(shadow_field)[0],
                u2(shadow_field)[1],
                0x60,
                0xac,
            ],
            2,
            1,
        )),
    );
    (base, child, mixin)
}

#[test]
fn inherited_shadow_accessor_and_invoker_resolve_through_superclass() {
    let (mut base, mut child, mut mixin) = build_inherited_classes();
    let mut classes = BTreeMap::new();
    classes.insert("test/Base".into(), base.to_bytes().unwrap());
    classes.insert("test/Child".into(), child.to_bytes().unwrap());
    classes.insert("test/ChildMixin".into(), mixin.to_bytes().unwrap());
    let config = MixinConfig {
        name: "test.mixins.json".into(),
        priority: 1000,
        package: "test".into(),
        mixins: vec!["test/ChildMixin".into()],
        client: Vec::new(),
        server: Vec::new(),
    };
    let report = transform(&mut classes, &[config]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    let mut pool = Classes::default();
    for bytes in classes.values() {
        pool.insert(bytes).unwrap();
    }
    let mut vm = Vm::new(pool, Limits::default());
    let mut host = Host;
    let obj = vm.construct(&mut host, "test/Child", "()V", &[]).unwrap();
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Child", "getBaseValue", "()I"), &[])
            .unwrap(),
        I(7)
    );
    vm.call(
        &mut host,
        obj,
        &Method::new("test/Child", "setBaseValue", "(I)V"),
        &[I(11)],
    )
    .unwrap();
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Child", "getBaseValue", "()I"), &[])
            .unwrap(),
        I(11)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Child", "callBase", "()I"), &[])
            .unwrap(),
        I(8)
    );
    assert_eq!(
        vm.call(
            &mut host,
            obj,
            &Method::new("test/Child", "nclr$mixin$ChildMixin$useInherited", "()I"),
            &[]
        )
        .unwrap(),
        I(19)
    );
    assert_eq!(
        vm.call(&mut host, obj, &Method::new("test/Child", "childMethod", "()I"), &[])
            .unwrap(),
        I(9)
    );
}

fn build_lambda_target() -> ClassFile {
    let mut target = ClassFile::new("test/LambdaTarget", "java/lang/Object", 0x0021).unwrap();
    let object_init = target
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    target.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
    );
    target.add_method(0x0001, "run", "()I", Some(code(&[0x03, 0xac], 1, 1)));
    target
}

fn build_lambda_mixin() -> ClassFile {
    let mut mixin = ClassFile::new("test/LambdaMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class("Ltest/LambdaTarget;".into())]),
            ),
        )
        .unwrap();
    mixin.add_method(0x000a, "twice", "(I)I", Some(code(&[0x1a, 0x05, 0x68, 0xac], 2, 1)));
    let metafactory = mixin
        .methodref(
            "java/lang/invoke/LambdaMetafactory",
            "metafactory",
            "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodType;Ljava/lang/invoke/MethodHandle;Ljava/lang/invoke/MethodType;)Ljava/lang/invoke/CallSite;",
            false,
        )
        .unwrap();
    let bootstrap_handle = mixin.method_handle(6, metafactory).unwrap();
    let sam_type = mixin.method_type("(I)I").unwrap();
    let impl_ref = mixin
        .methodref("test/LambdaMixin", "twice", "(I)I", false)
        .unwrap();
    let impl_handle = mixin.method_handle(6, impl_ref).unwrap();
    let instantiated_type = mixin.method_type("(I)I").unwrap();
    let bootstrap = mixin
        .add_bootstrap_method(bootstrap_handle, &[sam_type, impl_handle, instantiated_type])
        .unwrap();
    let indy = mixin
        .invoke_dynamic(
            bootstrap,
            "applyAsInt",
            "()Ljava/util/function/IntUnaryOperator;",
        )
        .unwrap();
    let apply_ref = mixin
        .methodref("java/util/function/IntUnaryOperator", "applyAsInt", "(I)I", true)
        .unwrap();
    mixin.add_method(
        0x0001,
        "run",
        "()I",
        Some(code(
            &[
                0xba,
                u2(indy)[0],
                u2(indy)[1],
                0x00,
                0x00,
                0x4c,
                0x2b,
                0x08,
                0xb9,
                u2(apply_ref)[0],
                u2(apply_ref)[1],
                0x02,
                0x00,
                0xac,
            ],
            2,
            2,
        )),
    );
    mixin
        .annotate_method(
            "run",
            "()I",
            Annotation::new("org/spongepowered/asm/mixin/Overwrite"),
        )
        .unwrap();
    mixin
}

fn build_ctor_target() -> ClassFile {
    let mut target = ClassFile::new("test/CtorTarget", "java/lang/Object", 0x0021).unwrap();
    target.add_field(0x0002, "value", "I");
    let object_init = target
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    let value_field = target.fieldref("test/CtorTarget", "value", "I").unwrap();
    target.add_method(
        0x0002,
        "<init>",
        "(I)V",
        Some(code(
            &[
                0x2a,
                0xb7,
                u2(object_init)[0],
                u2(object_init)[1],
                0x2a,
                0x1b,
                0xb5,
                u2(value_field)[0],
                u2(value_field)[1],
                0xb1,
            ],
            2,
            2,
        )),
    );
    target.add_method(
        0x0001,
        "getValue",
        "()I",
        Some(code(&[0x2a, 0xb4, u2(value_field)[0], u2(value_field)[1], 0xac], 1, 1)),
    );
    target
}

fn build_ctor_mixin() -> ClassFile {
    let mut mixin = ClassFile::new("test/CtorMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class("Ltest/CtorTarget;".into())]),
            ),
        )
        .unwrap();
    mixin.add_method(
        0x0009,
        "create",
        "(I)Ltest/CtorTarget;",
        Some(code(&[0x01, 0xb0], 1, 1)),
    );
    mixin
        .annotate_method(
            "create",
            "(I)Ltest/CtorTarget;",
            Annotation::new(INVOKER).value("value", AnnotationValue::String("<init>".into())),
        )
        .unwrap();
    mixin
}

fn build_interface_target() -> ClassFile {
    let mut target = ClassFile::new("test/InterfaceTarget", "java/lang/Object", 0x0601).unwrap();
    target.add_method(0x0001, "defaultMethod", "()I", Some(code(&[0x04, 0xac], 1, 1)));
    target
}

fn build_interface_impl() -> ClassFile {
    let mut class = ClassFile::new("test/InterfaceImpl", "java/lang/Object", 0x0021).unwrap();
    let iface = class.class("test/InterfaceTarget").unwrap();
    class.interfaces.push(iface);
    let object_init = class
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    class.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
    );
    let default_ref = class
        .methodref("test/InterfaceTarget", "defaultMethod", "()I", true)
        .unwrap();
    class.add_method(
        0x0001,
        "callDefault",
        "()I",
        Some(code(
            &[0x2a, 0xb9, u2(default_ref)[0], u2(default_ref)[1], 0x01, 0x00, 0xac],
            1,
            1,
        )),
    );
    class
}

fn build_interface_mixin() -> ClassFile {
    let mut mixin = ClassFile::new("test/InterfaceMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class(
                    "Ltest/InterfaceTarget;".into(),
                )]),
            ),
        )
        .unwrap();
    let set_return = mixin
        .methodref(CALLBACK_RETURNABLE, "setReturnValue", "(Ljava/lang/Object;)V", false)
        .unwrap();
    let integer_value = mixin
        .methodref("java/lang/Integer", "valueOf", "(I)Ljava/lang/Integer;", false)
        .unwrap();
    mixin.add_method(
        0x0001,
        "injectDefault",
        "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V",
        Some(code(
            &[
                0x2b,
                0x10,
                42,
                0xb8,
                u2(integer_value)[0],
                u2(integer_value)[1],
                0xb6,
                u2(set_return)[0],
                u2(set_return)[1],
                0xb1,
            ],
            2,
            2,
        )),
    );
    mixin
        .annotate_method(
            "injectDefault",
            "(Lorg/spongepowered/asm/mixin/injection/callback/CallbackInfoReturnable;)V",
            Annotation::new(INJECT)
                .value("method", AnnotationValue::String("defaultMethod".into()))
                .value("at", AnnotationValue::Annotation(at("HEAD", None)))
                .value("cancellable", AnnotationValue::Boolean(true)),
        )
        .unwrap();
    mixin
}

fn build_slice_target() -> ClassFile {
    let mut target = ClassFile::new("test/SliceTarget", "java/lang/Object", 0x0021).unwrap();
    target.add_field(0x0009, "marker", "I");
    target.add_field(0x0009, "end", "I");
    let object_init = target
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    target.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
    );
    target.add_method(0x0001, "helper", "()I", Some(code(&[0x06, 0xac], 1, 1)));
    let helper = target
        .methodref("test/SliceTarget", "helper", "()I", false)
        .unwrap();
    let marker = target.fieldref("test/SliceTarget", "marker", "I").unwrap();
    let end = target.fieldref("test/SliceTarget", "end", "I").unwrap();
    target.add_method(
        0x0001,
        "sliceTarget",
        "()I",
        Some(code(
            &[
                0x2a,
                0xb6,
                u2(helper)[0],
                u2(helper)[1],
                0x3c,
                0xb2,
                u2(marker)[0],
                u2(marker)[1],
                0x57,
                0x2a,
                0xb6,
                u2(helper)[0],
                u2(helper)[1],
                0x3d,
                0xb2,
                u2(end)[0],
                u2(end)[1],
                0x57,
                0x1b,
                0x1c,
                0x60,
                0xac,
            ],
            2,
            3,
        )),
    );
    target
}

fn build_slice_mixin() -> ClassFile {
    let mut mixin = ClassFile::new("test/SliceMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class("Ltest/SliceTarget;".into())]),
            ),
        )
        .unwrap();
    mixin.add_method(0x0002, "double", "(I)I", Some(code(&[0x1b, 0x05, 0x68, 0xac], 2, 2)));
    let slice = Annotation::new("org/spongepowered/asm/mixin/injection/Slice")
        .value(
            "from",
            AnnotationValue::Annotation(at("FIELD", Some("Ltest/SliceTarget;marker:I"))),
        )
        .value(
            "to",
            AnnotationValue::Annotation(at("FIELD", Some("Ltest/SliceTarget;end:I"))),
        );
    mixin
        .annotate_method(
            "double",
            "(I)I",
            Annotation::new("com/llamalad7/mixinextras/injector/ModifyExpressionValue")
                .value("method", AnnotationValue::String("sliceTarget".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(at("INVOKE", Some("Ltest/SliceTarget;helper()I"))),
                )
                .value("slice", AnnotationValue::Annotation(slice)),
        )
        .unwrap();
    mixin
}

fn build_wrap_args_target() -> ClassFile {
    let mut target = ClassFile::new("test/WrapArgsTarget", "java/lang/Object", 0x0021).unwrap();
    let object_init = target
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    target.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(object_init)[0], u2(object_init)[1], 0xb1], 1, 1)),
    );
    let helper = target
        .methodref("test/WrapArgsTarget", "helper", "(I)I", false)
        .unwrap();
    target.add_method(0x0009, "helper", "(I)I", Some(code(&[0x1a, 0x05, 0x68, 0xac], 2, 1)));
    target.add_method(
        0x0001,
        "sum",
        "(II)I",
        Some(code(
            &[0x1b, 0x1c, 0x60, 0xb8, u2(helper)[0], u2(helper)[1], 0xac],
            2,
            3,
        )),
    );
    target
}

fn build_wrap_args_mixin() -> ClassFile {
    let mut mixin = ClassFile::new("test/WrapArgsMixin", "java/lang/Object", 0x0421).unwrap();
    mixin
        .annotate_class(
            Annotation::new(MIXIN).value(
                "value",
                AnnotationValue::Array(vec![AnnotationValue::Class(
                    "Ltest/WrapArgsTarget;".into(),
                )]),
            ),
        )
        .unwrap();
    let operation_call = mixin
        .methodref(
            "com/llamalad7/mixinextras/injector/wrapoperation/Operation",
            "call",
            "([Ljava/lang/Object;)Ljava/lang/Object;",
            true,
        )
        .unwrap();
    let object_class = mixin.class("java/lang/Object").unwrap();
    let integer_class = mixin.class("java/lang/Integer").unwrap();
    let integer_value = mixin
        .methodref("java/lang/Integer", "intValue", "()I", false)
        .unwrap();
    let integer_box = mixin
        .methodref("java/lang/Integer", "valueOf", "(I)Ljava/lang/Integer;", false)
        .unwrap();
    mixin.add_method(
        0x000a,
        "wrapSum",
        "(ILcom/llamalad7/mixinextras/injector/wrapoperation/Operation;II)I",
        Some(code(
            &[
                0x2b,
                0x04,
                0xbd,
                u2(object_class)[0],
                u2(object_class)[1],
                0x59,
                0x03,
                0x1a,
                0xb8,
                u2(integer_box)[0],
                u2(integer_box)[1],
                0x53,
                0xb9,
                u2(operation_call)[0],
                u2(operation_call)[1],
                0x02,
                0x00,
                0xc0,
                u2(integer_class)[0],
                u2(integer_class)[1],
                0xb6,
                u2(integer_value)[0],
                u2(integer_value)[1],
                0x1c,
                0x60,
                0x1d,
                0x60,
                0xac,
            ],
            5,
            4,
        )),
    );
    mixin
        .annotate_method(
            "wrapSum",
            "(ILcom/llamalad7/mixinextras/injector/wrapoperation/Operation;II)I",
            Annotation::new("com/llamalad7/mixinextras/injector/wrapoperation/WrapOperation")
                .value("method", AnnotationValue::String("sum".into()))
                .value(
                    "at",
                    AnnotationValue::Annotation(at(
                        "INVOKE",
                        Some("Ltest/WrapArgsTarget;helper(I)I"),
                    )),
                ),
        )
        .unwrap();
    mixin
}

#[test]
fn advanced_mixins_invokedynamic_invoker_interface_slice_and_wrap_args_execute() {
    let mut classes = BTreeMap::new();
    for mut class in [
        build_lambda_target(),
        build_lambda_mixin(),
        build_ctor_target(),
        build_ctor_mixin(),
        build_interface_target(),
        build_interface_impl(),
        build_interface_mixin(),
        build_slice_target(),
        build_slice_mixin(),
        build_wrap_args_target(),
        build_wrap_args_mixin(),
    ] {
        classes.insert(class.this_name().unwrap(), class.to_bytes().unwrap());
    }
    let config = MixinConfig {
        name: "test.advanced.mixins.json".into(),
        priority: 1000,
        package: "test".into(),
        mixins: vec![
            "test/LambdaMixin".into(),
            "test/CtorMixin".into(),
            "test/InterfaceMixin".into(),
            "test/SliceMixin".into(),
            "test/WrapArgsMixin".into(),
        ],
        client: Vec::new(),
        server: Vec::new(),
    };
    let report = transform(&mut classes, &[config]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    let mut pool = Classes::default();
    for bytes in classes.values() {
        pool.insert(bytes).unwrap();
    }
    let mut vm = Vm::new(pool, Limits::default());
    let mut host = Host;
    let lambda = vm.construct(&mut host, "test/LambdaTarget", "()V", &[]).unwrap();
    assert_eq!(
        vm.call(&mut host, lambda, &Method::new("test/LambdaTarget", "run", "()I"), &[])
            .unwrap(),
        I(10)
    );
    let created = vm
        .call_static(
            &mut host,
            &Method::new("test/CtorTarget", "create", "(I)Ltest/CtorTarget;"),
            &[I(7)],
        )
        .unwrap();
    assert_eq!(
        vm.call(&mut host, created, &Method::new("test/CtorTarget", "getValue", "()I"), &[])
            .unwrap(),
        I(7)
    );
    let implementation = vm
        .construct(&mut host, "test/InterfaceImpl", "()V", &[])
        .unwrap();
    assert_eq!(
        vm.call(
            &mut host,
            implementation,
            &Method::new("test/InterfaceImpl", "callDefault", "()I"),
            &[]
        )
        .unwrap(),
        I(42)
    );
    let slice = vm.construct(&mut host, "test/SliceTarget", "()V", &[]).unwrap();
    assert_eq!(
        vm.call(&mut host, slice, &Method::new("test/SliceTarget", "sliceTarget", "()I"), &[])
            .unwrap(),
        I(9)
    );
    let wrap = vm.construct(&mut host, "test/WrapArgsTarget", "()V", &[]).unwrap();
    assert_eq!(
        vm.call(&mut host, wrap, &Method::new("test/WrapArgsTarget", "sum", "(II)I"), &[I(3), I(4)])
            .unwrap(),
        I(21)
    );
}

#[test]
fn overlay_unmodified_methods_fall_back_to_host_bindings() {
    let mut base = ClassFile::new("test/OverlayBase", "java/lang/Object", 0x0021).unwrap();
    let base_object_init = base
        .methodref("java/lang/Object", "<init>", "()V", false)
        .unwrap();
    base.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(base_object_init)[0], u2(base_object_init)[1], 0xb1], 1, 1)),
    );
    base.add_method(0x0001, "inherited", "()I", Some(code(&[0x10, 0x07, 0xac], 1, 1)));
    let mut target = ClassFile::new("test/OverlayTarget", "test/OverlayBase", 0x0021).unwrap();
    let base_init = target
        .methodref("test/OverlayBase", "<init>", "()V", false)
        .unwrap();
    target.add_method(
        0x0001,
        "<init>",
        "()V",
        Some(code(&[0x2a, 0xb7, u2(base_init)[0], u2(base_init)[1], 0xb1], 1, 1)),
    );
    target.add_method(0x0001, "hostOnly", "()I", Some(code(&[0x04, 0xac], 1, 1)));
    target.add_method(0x0001, "modified", "()I", Some(code(&[0x05, 0xac], 1, 1)));
    let mut pool = Classes::default();
    pool.insert(&base.to_bytes().unwrap()).unwrap();
    pool.insert(&target.to_bytes().unwrap()).unwrap();
    pool.set_overlay_methods(
        "test/OverlayTarget",
        vec![
            ("<init>".into(), "()V".into()),
            ("modified".into(), "()I".into()),
        ],
    );
    let mut vm = Vm::new(pool, Limits::default());
    let mut host = Host;
    let object = vm
        .construct(&mut host, "test/OverlayTarget", "()V", &[])
        .unwrap();
    assert_eq!(
        vm.call(
            &mut host,
            object,
            &Method::new("test/OverlayTarget", "hostOnly", "()I"),
            &[]
        )
        .unwrap(),
        I(99)
    );
    assert_eq!(
        vm.call(
            &mut host,
            object,
            &Method::new("test/OverlayTarget", "modified", "()I"),
            &[]
        )
        .unwrap(),
        I(2)
    );
    assert_eq!(
        vm.call(
            &mut host,
            object,
            &Method::new("test/OverlayTarget", "inherited", "()I"),
            &[]
        )
        .unwrap(),
        I(7)
    );
}
