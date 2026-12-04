use zerocopy::FromZeroes;

use super::{save_tmvs_rust, RefMvsBlock, RefMvsMvPair, RefMvsTemporalBlock};
use crate::align::AlignedVec64;
use crate::disjoint_mut::{DisjointMut, DisjointMutArcSlice};
use crate::levels::{BlockSize, Mv};

/// An 8x8 block predicted from reference 1 alone with `mv`.
fn inter_block(mv: Mv) -> RefMvsBlock {
    RefMvsBlock {
        mv: RefMvsMvPair { mv: [mv, Mv::ZERO] },
        r#ref: [1, -1].into(),
        bs: BlockSize::Bs8x8,
        mf: 0,
    }
}

/// A vector with `i16::MIN` in a component isn't saved for later frames'
/// projection, as in dav1d, which takes each component's `abs` as `int`
/// (32768, not below 4096). Such a vector is an inter block's in a damaged
/// stream: a reference of -16384 and a coded difference of -16384 sum to it in
/// a frame wide or tall enough that the reference isn't clamped nearer. `abs`
/// in `i16` panicked "attempt to negate with overflow" with overflow checks, and
/// without them wrapped to `i16::MIN`, so the vector was saved where dav1d
/// doesn't save it.
#[test]
fn a_vector_component_of_i16_min_is_not_projectable_as_in_dav1d() {
    // One row of two 8x8 blocks; `save_tmvs_rust` reads the second of each pair
    // of 4x4 entries.
    let mut r = AlignedVec64::new();
    r.resize(4, RefMvsBlock::new_zeroed());
    r[1] = inter_block(Mv { y: i16::MIN, x: 0 });
    r[3] = inter_block(Mv { y: -4095, x: 4095 });
    let r = DisjointMut::new(r);
    let rp = (0..2)
        .map(|_| RefMvsTemporalBlock::default())
        .collect::<DisjointMutArcSlice<_>>();
    let ref_sign = [1, 0, 0, 0, 0, 0, 0];
    save_tmvs_rust(2, &ref_sign, 2, 1, 0, 0, &r, &[0; 31], &rp.inner);
    let saved = rp.inner.index(0..2);
    assert!(saved[0] == RefMvsTemporalBlock::default());
    assert!(
        saved[1]
            == RefMvsTemporalBlock {
                mv: Mv { y: -4095, x: 4095 }.into_unaligned(),
                r#ref: 1,
            }
    );
}
