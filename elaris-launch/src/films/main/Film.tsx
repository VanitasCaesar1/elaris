import React from 'react';
import { AbsoluteFill, Img, staticFile, useCurrentFrame } from 'remotion';
import { creep, ease, fonts, Ground, Words } from '../../kit';

const T = { open: 0, reveal: 75, detail: 165, lockup: 270, end: 360 } as const;
export const JOINS = [{ at: T.reveal, len: 18 }, { at: T.detail, len: 18 }, { at: T.lockup, len: 20 }];
const lerp = (a: number, b: number, p: number) => a + (b - a) * p;
const Browser: React.FC = () => {
  const f = useCurrentFrame();
  const push = 1 + 0.035 * creep(f, T.open, T.end);
  const detail = ease.out(Math.max(0, Math.min(1, (f - T.detail) / 60)));
  const title = ease.out(Math.max(0, Math.min(1, (f - T.lockup) / 32)));
  return <AbsoluteFill style={{ justifyContent: 'center', alignItems: 'center' }}>
    <div style={{ position: 'absolute', width: '100%', height: '100%', background: '#111014' }} />
    <div style={{ position: 'absolute', width: 1100, height: 740, borderRadius: 28, overflow: 'hidden', border: '1px solid #8d7bb8', boxShadow: '0 30px 120px #000b, 0 0 70px #a98bff22', transform: `scale(${push + detail * .08}) translateY(${title * -120}px)`, opacity: 1 - title * .24 }}>
      <Img src={staticFile('assets/elaris_demo.png')} style={{ width: '100%', height: '100%', objectFit: 'cover' }} />
    </div>
    <div style={{ position: 'absolute', top: 110, color: '#fff', fontFamily: fonts.inter, fontSize: 76, fontWeight: 520, letterSpacing: '-.045em', transform: `translateY(${(1-title)*45}px) scale(${.92+title*.08})`, opacity: title }}>
      <Words text="Elaris" start={T.lockup} arrive="rise" style={{ color: '#fff' }} />
    </div>
    <div style={{ position: 'absolute', bottom: 108, color: '#c7b9ee', fontFamily: fonts.inter, fontSize: 34, fontWeight: 450, opacity: title, transform: `translateY(${(1-title)*24}px)` }}>Browse beyond the expected</div>
    <div style={{ position: 'absolute', inset: 0, pointerEvents: 'none', background: `radial-gradient(ellipse at 50% ${52-detail*22}%, #9c77ff14, transparent 60%)` }} />
  </AbsoluteFill>;
};
export const Film: React.FC = () => <AbsoluteFill><Ground color="#111014" /><Browser /></AbsoluteFill>;
export const duration = T.end;
