// "Hear the map": while it is on, the music of the zone the camera is over and the ambient sounds near it play from the
// client's own files, each sound fading with distance (heard within radius x 20). The browser's audio plays them; the
// studio reads each file as its sound editor does (sound_open, then sound_audio: an ADPCM file decoded to PCM). Loaded
// only when turned on (MapPage); draws nothing.

import { useEffect, useRef, type MutableRefObject } from "react";
import { api } from "../../../lib/api";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import type { V3, WorldDoc } from "../../world/mapModel";
import { clientAt, musicAt, pathsOf, soundZoneAt, soundsAt } from "./atmosphere";

/** How long music takes to come in and go out, in seconds. */
const FADE = 1.5;
/** How often the camera's place is listened to, in milliseconds. */
const EVERY = 100;

interface Playing {
  source: AudioBufferSourceNode;
  gain: GainNode;
}

/** The client's file `name` as sound, read once per page; null when the client has none or the browser cannot play it. */
function loader(archiveId: number, ctx: AudioContext, missing: (name: string) => void) {
  const kept = new Map<string, Promise<AudioBuffer | null>>();
  const read = async (name: string, music: boolean) => {
    const paths = pathsOf(name, music);
    const entry = (await mapsApi.files(archiveId, paths)).find((e): e is number => e !== null);
    if (entry === undefined) return null;
    const info = await api.soundOpen(archiveId, entry);
    try {
      const bytes = await api.soundAudio(info.soundId, false);
      return await ctx.decodeAudioData(bytes.slice().buffer);
    } finally {
      void api.soundClose(info.soundId).catch(() => undefined);
    }
  };
  return (name: string, music: boolean) => {
    const key = `${music ? "m" : "s"}:${name.toLowerCase()}`;
    let got = kept.get(key);
    if (!got) {
      got = read(name, music).catch(() => null);
      // A refusal after the page closed the context is not a missing file.
      void got.then((b) => b === null && ctx.state !== "closed" && missing(name));
      kept.set(key, got);
    }
    return got;
  };
}

function start(ctx: AudioContext, out: AudioNode, buffer: AudioBuffer, loop: boolean, gain: number): Playing {
  const g = ctx.createGain();
  g.gain.value = gain;
  g.connect(out);
  const source = ctx.createBufferSource();
  source.buffer = buffer;
  source.loop = loop;
  source.connect(g);
  source.start();
  return { source, gain: g };
}

function fadeOut(ctx: AudioContext, p: Playing, seconds: number) {
  const now = ctx.currentTime;
  p.gain.gain.cancelScheduledValues(now);
  p.gain.gain.setValueAtTime(p.gain.gain.value, now);
  p.gain.gain.linearRampToValueAtTime(0, now + seconds);
  p.source.stop(now + seconds + 0.05);
}

/** `listen`: set to the function the page calls with the camera's place after each picture. `missing`: told each
 *  name the client has no playable file for. */
export default function HearTheMap({ archiveId, doc, listen, missing }: { archiveId: number; doc: WorldDoc; listen: MutableRefObject<((camera: V3) => void) | null>; missing: (name: string) => void }) {
  const docRef = useRef(doc);
  docRef.current = doc;
  const missingRef = useRef(missing);
  missingRef.current = missing;

  useEffect(() => {
    const ctx = new AudioContext();
    void ctx.resume();
    const master = ctx.createGain();
    master.gain.value = 0.8;
    master.connect(ctx.destination);
    const load = loader(archiveId, ctx, (n) => missingRef.current(n));
    let music: { name: string; playing: Playing | null } | null = null;
    let zone: { row: number; playing: Playing | null } | null = null;
    const sounds = new Map<number, { name: string; playing: Playing | null }>();
    let last = 0, alive = true;

    const playMusic = (name: string | null) => {
      if ((music?.name ?? null) === name) return;
      if (music?.playing) fadeOut(ctx, music.playing, FADE);
      music = name === null ? null : { name, playing: null };
      if (name === null) return;
      const want = music;
      void load(name, true).then((b) => {
        if (!alive || !b || music !== want) return;
        const p = start(ctx, master, b, true, 0);
        p.gain.gain.setValueAtTime(0, ctx.currentTime);
        p.gain.gain.linearRampToValueAtTime(1, ctx.currentTime + FADE);
        want!.playing = p;
      });
    };
    /** A sound of the zone at random, and another when it ends, while the camera stays over the zone. */
    const playZone = (at: { row: number; names: string[] } | null) => {
      if ((zone?.row ?? null) === (at?.row ?? null)) return;
      if (zone?.playing) fadeOut(ctx, zone.playing, 0.5);
      zone = at && { row: at.row, playing: null };
      const want = zone, names = at?.names ?? [];
      const next = () => {
        if (!alive || zone !== want || !want) return;
        void load(names[Math.floor(Math.random() * names.length)]!, false).then((b) => {
          if (!alive || zone !== want || !b) return;
          want.playing = start(ctx, master, b, false, 0.7);
          want.playing.source.onended = next;
        });
      };
      next();
    };
    const playSounds = (heard: { row: number; name: string; gain: number }[]) => {
      for (const [row, s] of sounds)
        if (!heard.some((h) => h.row === row && h.name === s.name)) {
          if (s.playing) fadeOut(ctx, s.playing, 0.3);
          sounds.delete(row);
        }
      for (const h of heard) {
        const now = sounds.get(h.row);
        if (now) {
          now.playing?.gain.gain.setTargetAtTime(h.gain, ctx.currentTime, 0.1);
          continue;
        }
        const want = { name: h.name, playing: null as Playing | null };
        sounds.set(h.row, want);
        void load(h.name, false).then((b) => {
          if (alive && b && sounds.get(h.row) === want) want.playing = start(ctx, master, b, true, h.gain);
        });
      }
    };

    listen.current = (camera) => {
      const now = performance.now();
      if (now - last < EVERY) return;
      last = now;
      const p = clientAt(camera), d = docRef.current;
      playMusic(musicAt(d, p));
      playZone(soundZoneAt(d, p));
      playSounds(soundsAt(d, p));
    };
    return () => {
      alive = false;
      listen.current = null;
      void ctx.close();
    };
  }, [archiveId, listen]);

  return null;
}
