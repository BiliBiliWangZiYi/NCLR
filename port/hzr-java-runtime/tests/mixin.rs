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
            (CALLBACK_INFO | CALLBACK_RETURNABLE, "cancel", []) => {
                vm.set(o, "cancelled", I(1))?;
                Ok(Some(Void))
            }
            (CALLBACK_INFO | CALLBACK_RETURNABLE, "isCancelled", []) => {
                let cancelled = vm.obj(o)?.get("cancelled").map_or(0, |v| v.int().unwrap_or(0));
                Ok(Some(I(cancelled)))
            }
            (CALLBACK_RETURNABLE, "setReturnValue", [value]) => {
                vm.set(o, "returnValue", *value)?;
                Ok(Some(Void))
            }
            (CALLBACK_RETURNABLE, "getReturnValue", []) => {
                Ok(Some(vm.obj(o)?.get("returnValue").unwrap_or(Null)))
            }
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
