export const repository: string;
export const assetRoots: string[];
export function sourcePath(name: string): string;
export function restoreObjects(site: string): Promise<void>;
