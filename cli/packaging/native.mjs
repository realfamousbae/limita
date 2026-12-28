import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

const [target, installer] = process.argv.slice(2);
const name = 'lcommit-recap';
const executable = process.platform === 'win32' ? name + '.exe' : name;
const expectedVersion = name + ' ' + process.env.VERSION;
const maxExecutableBytes = 256 * 1024 * 1024;
const documents = ['LICENSE', 'THIRD_PARTY_NOTICES.md', 'README.md', 'README.en.md'];

function checkHost() {
  const host = execFileSync('rustc', ['-vV'], { encoding: 'utf8' });
  if (!host.split(/\r?\n/).includes('host: ' + target)) {
    throw new Error('The build requires the requested native Rust host');
  }
}

function build(channel) {
  const env = { ...process.env, LCOMMIT_DISTRIBUTION: channel };
  execFileSync('cargo', ['build', '--locked', '--release', '--target', target], {
    env,
    stdio: 'inherit',
  });

  // Both invocations use the same Cargo target directory for native libraries.
  // Keep the first executable before Cargo rebuilds it for the other channel.
  const directory = join('stage', channel);
  const file = join(directory, executable);
  mkdirSync(directory, { recursive: true });
  copyFileSync(join('target', target, 'release', executable), file);
  checkExecutable(file, channel);
  return file;
}

function checkExecutable(file, channel) {
  if (statSync(file).size > maxExecutableBytes) {
    throw new Error('Executable exceeds the updater extraction limit');
  }

  const version = execFileSync(file, ['--version'], { encoding: 'utf8' }).trim();
  if (version !== expectedVersion) {
    throw new Error('Unexpected version in ' + channel);
  }
  execFileSync(file, ['--help'], { stdio: 'inherit' });
}

checkHost();
const portable = build('portable');
const installed = build(installer);

const portableBytes = readFileSync(portable);
const installedBytes = readFileSync(installed);
if (portableBytes.equals(installedBytes)) {
  throw new Error('The distribution channels produced identical executables');
}

for (const file of documents) {
  copyFileSync(file, join('stage', 'portable', file));
}
