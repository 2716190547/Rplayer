export const REPO_URL = 'https://github.com/2716190547/Rplayer';
export const RELEASES_URL = `${REPO_URL}/releases`;
export const RELEASES_API_URL = 'https://api.github.com/repos/2716190547/Rplayer/releases?per_page=10';
export const FALLBACK_RELEASE_TAG = 'v0.2.0';

export type ReleaseAssetKey =
	| 'macos-dmg'
	| 'macos-zip'
	| 'win-setup'
	| 'win-zip'
	| 'linux-x64-deb'
	| 'linux-x64-tar'
	| 'linux-arm64-deb'
	| 'linux-arm64-tar'
	| 'android-arm64'
	| 'android-x64'
	| 'ios-ipa'
	| 'ios-sim'
	| 'web-wasm'
	| 'checksums';

export interface ResolvedRelease {
	tag: string;
	tagUrl: string;
	prerelease: boolean;
	assets: Record<ReleaseAssetKey, string>;
}

const ASSET_SUFFIXES: Record<Exclude<ReleaseAssetKey, 'checksums'>, string> = {
	'macos-dmg': '-macos-arm64.dmg',
	'macos-zip': '-macos-arm64.zip',
	'win-setup': '-windows-x86_64-setup.exe',
	'win-zip': '-windows-x86_64.zip',
	'linux-x64-deb': '-linux-x86_64.deb',
	'linux-x64-tar': '-linux-x86_64.tar.gz',
	'linux-arm64-deb': '-linux-aarch64.deb',
	'linux-arm64-tar': '-linux-aarch64.tar.gz',
	'android-arm64': '-android-arm64-v8a-test.apk',
	'android-x64': '-android-x86_64-test.apk',
	'ios-ipa': '-ios-arm64-unsigned.ipa',
	'ios-sim': '-ios-simulator-arm64.zip',
	'web-wasm': '-web-wasm.zip',
};

const SEMVER_TAG_RE = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/;

function parseSemver(tag: string): { nums: [number, number, number]; pre: string } | null {
	const match = SEMVER_TAG_RE.exec(tag.trim());
	if (!match) return null;
	return {
		nums: [Number(match[1]), Number(match[2]), Number(match[3])],
		pre: match[4] ?? '',
	};
}

export function compareSemver(a: string, b: string): -1 | 0 | 1 | null {
	const pa = parseSemver(a);
	const pb = parseSemver(b);
	if (!pa || !pb) return null;
	for (let i = 0; i < 3; i += 1) {
		if (pa.nums[i] > pb.nums[i]) return 1;
		if (pa.nums[i] < pb.nums[i]) return -1;
	}
	if (!pa.pre && pb.pre) return 1;
	if (pa.pre && !pb.pre) return -1;
	if (pa.pre === pb.pre) return 0;
	return pa.pre > pb.pre ? 1 : -1;
}

function buildReleaseForTag(
	tag: string,
	prerelease = false,
	overrides?: Partial<Record<ReleaseAssetKey, string>>
): ResolvedRelease {
	const baseDownload = `${RELEASES_URL}/download/${tag}`;
	const assets = {} as Record<ReleaseAssetKey, string>;
	for (const [key, suffix] of Object.entries(ASSET_SUFFIXES) as Array<
		[Exclude<ReleaseAssetKey, 'checksums'>, string]
	>) {
		assets[key] = overrides?.[key] ?? `${baseDownload}/Rplayer-${tag}${suffix}`;
	}
	assets.checksums = overrides?.checksums ?? `${baseDownload}/SHA256SUMS`;
	return {
		tag,
		tagUrl: `${RELEASES_URL}/tag/${tag}`,
		prerelease,
		assets,
	};
}

interface GithubReleaseDto {
	tag_name?: string;
	draft?: boolean;
	prerelease?: boolean;
	assets?: Array<{ name?: string; browser_download_url?: string }>;
}

let cachedReleasePromise: Promise<ResolvedRelease> | null = null;

async function fetchLatestRelease(): Promise<ResolvedRelease> {
	const envTag = process.env.RPLAYER_RELEASE_TAG?.trim();
	if (envTag && SEMVER_TAG_RE.test(envTag)) {
		return buildReleaseForTag(envTag, envTag.includes('-'));
	}

	const headers: Record<string, string> = {
		Accept: 'application/vnd.github+json',
		'User-Agent': 'rplayer-website-build',
	};
	const token = process.env.GITHUB_TOKEN?.trim();
	if (token) {
		headers.Authorization = `Bearer ${token}`;
	}

	try {
		const res = await fetch(RELEASES_API_URL, {
			headers,
			signal: AbortSignal.timeout(8000),
		});
		if (!res.ok) {
			return buildReleaseForTag(FALLBACK_RELEASE_TAG);
		}
		const list = (await res.json()) as GithubReleaseDto[];
		if (!Array.isArray(list)) {
			return buildReleaseForTag(FALLBACK_RELEASE_TAG);
		}
		const candidates = list.filter(
			(item) => !item.draft && typeof item.tag_name === 'string' && SEMVER_TAG_RE.test(item.tag_name.trim())
		);
		// Prefer latest stable release; fall back to newest prerelease if none is stable yet.
		const stable = candidates.find((item) => !item.prerelease);
		const picked = stable ?? candidates[0];
		if (!picked?.tag_name) {
			return buildReleaseForTag(FALLBACK_RELEASE_TAG);
		}
		const tag = picked.tag_name.trim();
		const cmp = compareSemver(tag, FALLBACK_RELEASE_TAG);
		if (cmp === null || cmp < 0) {
			return buildReleaseForTag(FALLBACK_RELEASE_TAG);
		}
		const assets = Array.isArray(picked.assets) ? picked.assets : [];
		const shaAsset = assets.find((a) => a.name === 'SHA256SUMS' && a.browser_download_url);
		if (!shaAsset?.browser_download_url) {
			return buildReleaseForTag(FALLBACK_RELEASE_TAG);
		}
		const overrides: Partial<Record<ReleaseAssetKey, string>> = {
			checksums: shaAsset.browser_download_url,
		};
		for (const [key, suffix] of Object.entries(ASSET_SUFFIXES) as Array<
			[Exclude<ReleaseAssetKey, 'checksums'>, string]
		>) {
			const found = assets.find((a) => a.name?.endsWith(suffix) && a.browser_download_url);
			if (found?.browser_download_url) {
				overrides[key] = found.browser_download_url;
			}
		}
		return buildReleaseForTag(tag, Boolean(picked.prerelease), overrides);
	} catch {
		return buildReleaseForTag(FALLBACK_RELEASE_TAG);
	}
}

export function getLatestRelease(): Promise<ResolvedRelease> {
	if (!cachedReleasePromise) {
		cachedReleasePromise = fetchLatestRelease();
	}
	return cachedReleasePromise;
}
