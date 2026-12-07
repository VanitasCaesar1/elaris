import React from 'react';
import { AbsoluteFill, Img, staticFile, useCurrentFrame } from 'remotion';
import { creep, ease, fonts, Ground, Words, Music, Cues, db } from '../../kit';
import { sfx } from '../../sfx';

const T = { open: 0, reveal: 75, detail: 165, lockup: 270, end: 360 } as const;
export const JOINS = [{ at: T.reveal, len: 18 }, { at: T.detail, len: 18 }, { at: T.lockup, len: 20 }];
const lerp = (a: number, b: number, p: number) => a + (b - a) * p;
const Browser: React.FC = () => {
  const f = useCurrentFrame();
  const push = 1.02 + 0.045 * creep(f, T.open, T.reveal);
  const detail = ease.out(Math.max(0, Math.min(1, (f - T.detail) / 16)));
  const title = ease.out(Math.max(0, Math.min(1, (f - T.lockup) / 24)));
  const cut = ease.out(Math.max(0, Math.min(1, (f - T.reveal) / 14)));
  return <AbsoluteFill style={{ justifyContent: 'center', alignItems: 'center' }}>
    <div style={{ position: 'absolute', width: '100%', height: '100%', background: '#111014' }} />
    <div style={{ position: 'absolute', width: 1720, height: 1033, borderRadius: 18, overflow: 'hidden', border: '1px solid #55565d', boxShadow: '0 24px 90px #000b', transform: `scale(${push + cut * .018 + detail * .035}) translate(${cut * -10}px, ${title * -155}px)`, opacity: 1 - title * .18 }}>
      <Img src={staticFile('assets/elaris_demo.png')} style={{ width: '100%', height: '100%', objectFit: 'cover', filter: 'saturate(.22) contrast(1.06)' }} />
    </div>
    <div style={{ position: 'absolute', top: 92, color: '#fff', fontFamily: fonts.inter, fontSize: 94, fontWeight: 520, letterSpacing: '-.045em', transform: `translateY(${(1-title)*28}px) scale(${.97+title*.03})`, filter: `blur(${(1-title)*12}px)`, opacity: title }}>
      <Words text="Elaris" start={T.lockup} arrive="blur" style={{ color: '#fff' }} />
    </div>
    <div style={{ position: 'absolute', bottom: 72, color: '#e1e1e5', fontFamily: fonts.inter, fontSize: 34, fontWeight: 450, filter: `blur(${(1-title)*10}px)`, opacity: title, transform: `translateY(${(1-title)*20}px)` }}>Browse beyond the expected</div>
  </AbsoluteFill>;
};
export const Film: React.FC = () => <AbsoluteFill><Ground color="#101115" /><Browser /><Music src="music/bed.mp3" startFrom={1.91} volume={0.26} fadeIn={12} fadeOut={36} duck={[75,165,270]} duckBy={0.22} /><Cues cues={[{ at: 75, ...sfx['kenney-interface-click_001'], volume: db(-13) }, { at: 165, ...sfx['kenney-interface-click_001'], volume: db(-13), rate: 1.08 }, { at: 270, ...sfx['kenney-interface-click_001'], volume: db(-14), rate: 0.94 }]} /></AbsoluteFill>;
export const duration = T.end;
