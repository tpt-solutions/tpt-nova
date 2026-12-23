//! Spot-checks of generated constants against the SPIR-V specification values.

use spirv::{
    Capability, Decoration, Dim, GlslStd450Op, ImageOperands, Op, StorageClass, MAGIC_NUMBER,
};

#[test]
fn magic_number_and_core_opcodes_match_the_spec() {
    assert_eq!(MAGIC_NUMBER, 0x0723_0203);
    assert_eq!(Op::Nop as u32, 0);
    assert_eq!(Op::IAdd as u32, 128);
    assert_eq!(Op::FAdd as u32, 129);
}

#[test]
fn enumerants_match_the_spec() {
    assert_eq!(Capability::Shader as u32, 1);
    assert_eq!(Decoration::BuiltIn as u32, 11);
    assert_eq!(StorageClass::Function as u32, 7);
    assert_eq!(Dim::Dim2D as u32, 1);
    assert_eq!(Dim::DimCube as u32, 3);
}

#[test]
fn khr_alias_constants_point_at_the_promoted_variant() {
    assert_eq!(Capability::DotProductKHR, Capability::DotProduct);
}

#[test]
fn glsl_extended_opcodes_are_present() {
    assert_eq!(GlslStd450Op::Round as u32, 1);
}

#[test]
fn bit_flags_combine_and_truncate() {
    let mut f = ImageOperands::empty();
    assert!(f.is_empty());
    f.set(ImageOperands::LOD, true);
    f |= ImageOperands::BIAS;
    assert!(f.contains(ImageOperands::LOD));
    assert_eq!(f.bits(), 0x2 | 0x1);
    f.set(ImageOperands::LOD, false);
    assert_eq!(f, ImageOperands::BIAS);
    assert_eq!(
        ImageOperands::from_bits_truncate(0xffff_ffff).bits() & !0x1ffff,
        0
    );
}
