// Signs an installer, so that Moray accepts it as an update: node sign.mjs <file> <version>
// writes <file>.sig. The private key stays outside of the repository, in the home folder;
// node sign.mjs --new-key makes one, and its public half goes into the program.
import { createPrivateKey, createPublicKey, generateKeyPairSync, sign } from 'node:crypto'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'

export const KEY = join(homedir(), '.moray', 'update-key.pem')

/** The version is signed too, or an old installer could pass for a new one. */
export const signature = (version, bytes) =>
  sign('sha256', Buffer.concat([Buffer.from(version + '\n'), bytes]), { key: createPrivateKey(readFileSync(KEY)), dsaEncoding: 'ieee-p1363' })

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [file, version] = process.argv.slice(2)
  if (file === '--new-key') {
    const { privateKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' })
    mkdirSync(join(KEY, '..'), { recursive: true })
    writeFileSync(KEY, privateKey.export({ type: 'pkcs8', format: 'pem' }), { flag: 'wx' }) // never replaces one
    const { x, y } = createPublicKey(privateKey).export({ format: 'jwk' })
    writeFileSync('src/update.key', Buffer.concat([Buffer.from(x, 'base64url'), Buffer.from(y, 'base64url')]))
  } else if (/^\d+\.\d+\.\d+$/.test(version)) {
    writeFileSync(file + '.sig', signature(version, readFileSync(file)))
  } else {
    throw new Error('usage: node sign.mjs <file> <version>')
  }
}
