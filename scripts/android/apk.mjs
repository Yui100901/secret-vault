// Apply the same application, architecture and privacy checks before and after signing.
export function checkApk(info, manifest, { identifier, version, minSdkVersion, abi }) {
  const pkg = /^package: name='([^']+)' versionCode='([1-9]\d*)' versionName='([^']+)'/.exec(info)
  if (!pkg || pkg[1] !== identifier || pkg[3] !== version || Number(pkg[2]) > 2100000000 ||
      !info.includes(`sdkVersion:'${minSdkVersion}'`) || /^native-code: (.+)$/m.exec(info)?.[1].trim() !== `'${abi}'` ||
      info.includes('application-debuggable') || !/android:allowBackup[^\n]*0x0\s*$/m.test(manifest) ||
      /android\.permission\.(INTERNET|MANAGE_EXTERNAL_STORAGE|READ_EXTERNAL_STORAGE|WRITE_EXTERNAL_STORAGE)/.test(manifest)) {
    throw new Error('Unexpected APK metadata, backup policy or permissions')
  }
  return Number(pkg[2])
}

export function checkUpgrade(code, previous) {
  if (!/^(0|[1-9]\d*)$/.test(previous) || !(code > Number(previous))) {
    throw new Error('Expected versionCode greater than the last signed build')
  }
}

export function checkSigner(output, expected) {
  const fingerprints = [...output.matchAll(/^Signer #\d+ certificate SHA-256 digest: ([a-f\d]+)\s*$/gim)]
  if (!/^[a-f\d]{64}$/i.test(expected) || fingerprints.length !== 1 ||
      fingerprints[0][1].toLowerCase() !== expected.toLowerCase()) {
    throw new Error('Missing, multiple or unexpected signing identities')
  }
}

export function checkRunner(env) {
  if (env.SV_SIGNING_APPROVED !== 'yes' || (env.CI && !env.GITHUB_ACTIONS) ||
      (env.GITHUB_ACTIONS && (env.GITHUB_EVENT_NAME !== 'workflow_dispatch' ||
        env.GITHUB_REF !== 'refs/heads/main' || env.GITHUB_REPOSITORY !== 'Yui100901/secret-vault'))) {
    throw new Error('Use an approved, isolated release runner')
  }
}
