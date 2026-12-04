use zerocopy::FromZeroes;

use super::{
    add_temporal_candidate, save_tmvs_rust, RefMvsBlock, RefMvsCandidate, RefMvsFrame,
    RefMvsMvPair, RefMvsTemporalBlock,
};
use crate::align::AlignedVec64;
use crate::disjoint_mut::{DisjointMut, DisjointMutArcSlice};
use crate::env::get_gmv_2d;
use crate::include::dav1d::headers::{
    Rav1dFrameHeader, Rav1dWarpedMotionParams, Rav1dWarpedMotionType,
};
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

/// The global motion context of a single-reference block from its first
/// temporal candidate: whether the candidate is 16 or more from the global
/// motion vector of the reference's affine model at the block (`zoom` is the
/// model's `matrix[2] - 0x10000`), as dav1d computes it in `int`. The block is
/// 8x8, at 4x4 column `bx4` of the top row; the candidate is a saved vector of
/// (`saved_x`, 0) whose reference was 1 frame away, projected to a reference
/// 31 frames away.
fn globalmv_ctx(hdr: &Rav1dFrameHeader, zoom: i32, bx4: i32, saved_x: i16) -> (i32, Mv) {
    let model = Rav1dWarpedMotionParams {
        r#type: Rav1dWarpedMotionType::Affine,
        matrix: [0, 0, 0x10000 + zoom, 0, 0, 0x10000],
        abcd: Default::default(),
    };
    let tgmv = [get_gmv_2d(&model, bx4, 0, 2, 2, hdr), Mv::ZERO];
    let rf = RefMvsFrame {
        pocdiff: [31, 0, 0, 0, 0, 0, 0],
        ..Default::default()
    };
    let saved = RefMvsTemporalBlock {
        mv: Mv { y: 0, x: saved_x }.into_unaligned(),
        r#ref: 1,
    };
    let mut mvstack = [RefMvsCandidate::default(); 8];
    let mut cnt = 0;
    let mut ctx = 0;
    add_temporal_candidate(
        &rf,
        &mut mvstack,
        &mut cnt,
        saved,
        [1, -1].into(),
        Some((&mut ctx, &tgmv)),
        hdr,
    );
    assert_eq!(cnt, 1);
    (ctx, tgmv[0])
}

/// A global motion vector can be anything in `i16`: the affine model's vector
/// is cut to `i16`, and in a frame wide or tall enough it is far out. A
/// projected candidate is within 1 << 14, so its difference from such a vector
/// can leave `i16`, which panicked "attempt to subtract with overflow" with
/// overflow checks.
#[test]
fn the_global_motion_context_of_a_candidate_past_i16_is_dav1d_s() {
    // A block at x = 20000 under the largest shrink a frame header codes: the
    // model's vector is -20003, the candidate's 16383, 36386 apart.
    let hdr = Rav1dFrameHeader {
        hp: true,
        ..Default::default()
    };
    let (ctx, gmv) = globalmv_ctx(&hdr, -2 * 4096, 5000, 4095);
    assert_eq!((gmv.y, gmv.x), (0, -20003));
    assert_eq!(ctx, 1);
}

/// A candidate exactly `i16::MIN` from the global motion vector: the
/// difference's `abs` in `i16` panicked "attempt to negate with overflow" with
/// overflow checks, and without them wrapped to `i16::MIN`, which gave the
/// context 0 where dav1d's is 1.
#[test]
fn the_global_motion_context_of_a_candidate_i16_min_away_is_dav1d_s() {
    // Whole pixels, a block at x = 16380 under the largest zoom: the model's
    // vector is 16384, the candidate's -16384.
    let hdr = Rav1dFrameHeader {
        force_integer_mv: true,
        hp: false,
        ..Default::default()
    };
    let (ctx, gmv) = globalmv_ctx(&hdr, 2 * 4096, 4095, -4095);
    assert_eq!((gmv.y, gmv.x), (0, 16384));
    assert_eq!(ctx, 1);
}
