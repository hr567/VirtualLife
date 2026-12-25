interface Navigator {
  readonly gpu?: {requestAdapter(): Promise<unknown>};
  readonly connection?: EventTarget & { saveData?: boolean; effectiveType?: string };
}

// The WASM bindings and content-addressed catalog are generated after checkout.
declare module '*wasm/virtual_life_web.js' {
  export default function init(): Promise<unknown>;
}
declare module '*edge/objects.json' {
  const catalog: Record<string, {pack: string; start: number; length: number; hash: string; type: string}>;
  export default catalog;
}
