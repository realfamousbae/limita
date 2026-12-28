import { execFileSync } from 'node:child_process';
import {
  createHash,
  createPrivateKey,
  createPublicKey,
  generateKeyPairSync,
  sign,
  verify,
} from 'node:crypto';
import { appendFileSync, lstatSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const directory = 'bundle/files';
const isRelease = process.env.RELEASE === 'true';
const maxAssetBytes = 512 * 1024 * 1024;
const maxManifestBytes = 128 * 1024;
const publicKeyBytes = 32;
const signatureBytes = 64;

// Keep the signing key out of the environment inherited by Cargo.
const signingKeyBase64 = process.env.LCOMMIT_UPDATE_PRIVATE_KEY;
delete process.env.LCOMMIT_UPDATE_PRIVATE_KEY;

function check(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

function packageVersion() {
  const args = ['metadata', '--locked', '--no-deps', '--format-version', '1'];
  const metadata = execFileSync('cargo', args);
  const { packages } = JSON.parse(metadata);
  check(packages.length === 1 && packages[0].name === 'lcommit-recap', 'Unexpected Cargo package');

  const version = packages[0].version;
  const stable = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
  check(stable.test(version), 'Expected a stable, numeric X.Y.Z version');

  const [major, minor, patch] = version.split('.').map(Number);
  const fitsMsi = major <= 255 && minor <= 255 && patch <= 65535;
  check(fitsMsi, 'Version exceeds Windows Installer limits');

  if (isRelease) {
    check(process.env.GITHUB_REPOSITORY === 'realfamousbae/lcommit-recap', 'Unexpected repository');
    check(process.env.GITHUB_REF === 'refs/tags/v' + version, 'Tag does not match Cargo.toml');
  }
  return version;
}

const version = packageVersion();
const tag = 'v' + version;
const suffixes = [
  'macos-universal.pkg',
  'macos-arm64.tar.gz',
  'macos-x64.tar.gz',
  'linux-x64.tar.gz',
  'linux-amd64.deb',
  'windows-x64.zip',
  'windows-x64.msi',
];
const packageFiles = suffixes.map(suffix => 'lcommit-recap-' + version + '-' + suffix).sort();
const bundleFiles = [...packageFiles, 'latest.json', 'latest.json.sig', 'SHA256SUMS'].sort();

function note(locale) {
  const path = join('docs', 'releases', version + '.' + locale + '.md');
  const contents = readFileSync(path, 'utf8');
  const body = contents.replace(/\r\n/g, '\n').trim();
  check(body.length > 0, 'Empty release note: ' + path);
  return body;
}

const notes = { ru: note('ru'), en: note('en') };

function checkNames(actual, expected) {
  const sorted = JSON.stringify(actual.sort());
  check(sorted === JSON.stringify(expected), 'Missing, duplicated or unexpected release files');
}

function decodeBase64(value) {
  check(Boolean(value), 'Missing release key or signature');
  const bytes = Buffer.from(value, 'base64');
  check(bytes.toString('base64') === value, 'Expected canonical, single-line base64');
  return bytes;
}

function publicKey() {
  const raw = decodeBase64(process.env.LCOMMIT_UPDATE_PUBLIC_KEY);
  check(raw.length === publicKeyBytes, 'Expected a 32-byte Ed25519 public key');

  return createPublicKey({
    key: { kty: 'OKP', crv: 'Ed25519', x: raw.toString('base64url') },
    format: 'jwk',
  });
}

function prepare() {
  const output = process.env.GITHUB_OUTPUT;
  appendFileSync(output, 'version=' + version + '\n');

  if (isRelease) {
    publicKey();
    appendFileSync(output, 'public=' + process.env.LCOMMIT_UPDATE_PUBLIC_KEY + '\n');
    return;
  }

  // This throwaway pair has no authority over installed release builds.
  const pair = generateKeyPairSync('ed25519');
  const publicJwk = pair.publicKey.export({ format: 'jwk' });
  const raw = Buffer.from(publicJwk.x, 'base64url');
  const testKey = pair.privateKey.export({ format: 'der', type: 'pkcs8' });

  appendFileSync(output, 'public=' + raw.toString('base64') + '\n');
  appendFileSync(output, 'test_key=' + testKey.toString('base64') + '\n');
}

function asset(name) {
  const path = join(directory, name);
  const stat = lstatSync(path);
  check(stat.isFile() && stat.size > 0, 'Invalid release file: ' + name);
  check(stat.size <= maxAssetBytes, 'File exceeds the updater download limit: ' + name);

  const bytes = readFileSync(path);
  const sha256 = createHash('sha256').update(bytes).digest('hex');
  return { name, size: stat.size, sha256 };
}

function manifest(date) {
  check(/^\d{4}-\d{2}-\d{2}$/.test(date), 'Invalid release date');
  check(new Date(date).toISOString().slice(0, 10) === date, 'Invalid calendar date');

  // The verifier reconstructs these exact bytes, including the final newline.
  const data = { version, date, notes, assets: packageFiles.map(asset) };
  const bytes = Buffer.from(JSON.stringify(data, null, 2) + '\n');
  check(bytes.length <= maxManifestBytes, 'Release manifest exceeds the updater limit');
  return bytes;
}

function checksums() {
  const files = bundleFiles.filter(name => name !== 'SHA256SUMS');
  const lines = files.map(name => asset(name).sha256 + '  ' + name + '\n');
  return lines.join('');
}

function releaseText() {
  const signingNotes = {
    unsigned: [
      'Пакет macOS без подписи Apple Developer ID и нотарификации. Gatekeeper может заблокировать установку.',
      'The macOS package has no Apple Developer ID signature or notarization. Gatekeeper may block installation.',
    ],
    signed: [
      'Пакет macOS подписан Apple Developer ID. Нотарификация не выполнялась.',
      'The macOS package is Developer ID signed and has not been notarized.',
    ],
    notarized: [
      'Пакет macOS подписан Apple Developer ID и прошёл нотарификацию.',
      'The macOS package is Developer ID signed and notarized.',
    ],
  };
  const apple = signingNotes[process.env.APPLE_STATUS];
  check(Array.isArray(apple), 'Unknown Apple signing status');

  return ['## Русский', notes.ru, apple[0], '## English', notes.en, apple[1]].join('\n\n') + '\n';
}

function signingKey() {
  const der = decodeBase64(signingKeyBase64);
  const key = createPrivateKey({ key: der, format: 'der', type: 'pkcs8' });
  check(key.asymmetricKeyType === 'ed25519', 'Expected Ed25519 PKCS#8 private key');

  const derived = createPublicKey(key);
  check(derived.equals(publicKey()), 'The signing key does not match the compiled public key');
  return key;
}

function signManifest() {
  checkNames(readdirSync(directory), packageFiles);
  const key = signingKey();

  const date = new Date().toISOString().slice(0, 10);
  const bytes = manifest(date);
  const signature = sign(null, bytes, key);

  writeFileSync(join(directory, 'latest.json'), bytes);
  writeFileSync(join(directory, 'latest.json.sig'), signature.toString('base64'));
  writeFileSync(join(directory, 'SHA256SUMS'), checksums());
  writeFileSync('bundle/notes.md', releaseText());
}

function verifyBundle() {
  checkNames(readdirSync(directory), bundleFiles);

  const bytes = readFileSync(join(directory, 'latest.json'));
  const encoded = readFileSync(join(directory, 'latest.json.sig'), 'utf8');
  const signature = decodeBase64(encoded);
  check(signature.length === signatureBytes, 'Invalid manifest signature');
  check(verify(null, bytes, publicKey(), signature), 'Invalid manifest signature');

  const { date } = JSON.parse(bytes);
  const expected = manifest(date);
  check(bytes.equals(expected), 'Release files or metadata differ from the signed manifest');

  const actual = readFileSync(join(directory, 'SHA256SUMS'), 'utf8');
  check(actual === checksums(), 'Checksum file differs from the release contents');
}

function published() {
  publicKey();
  const event = readFileSync(process.env.GITHUB_EVENT_PATH);
  const { action, release } = JSON.parse(event);
  check(action === 'published' && release.tag_name === tag, 'Unexpected release event');
  check(!release.draft && !release.prerelease, 'Expected a stable published release');

  const files = release.assets.map(file => file.name);
  checkNames(files, bundleFiles);
}

switch (process.argv[2]) {
  case 'prepare':
    prepare();
    break;
  case 'sign':
    signManifest();
    break;
  case 'verify':
    verifyBundle();
    break;
  case 'published':
    published();
    break;
  default:
    throw new Error('Unknown release command');
}
