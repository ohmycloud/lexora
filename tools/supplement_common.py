#!/usr/bin/env python3
"""Reproduce the separately attributed Simple English supplement from a pinned raw snapshot."""
import gzip, hashlib, json, pathlib, unicodedata, urllib.parse, urllib.request
root = pathlib.Path(__file__).resolve().parents[1]
manifest = json.loads((root / 'data/supplement-manifest.json').read_text(encoding='utf-8'))
archive = root / '.local/sources/simplewiktionary-20261202.jsonl.gz'
archive.parent.mkdir(parents=True, exist_ok=True)
if not archive.exists():
    temporary = archive.with_suffix('.download')
    urllib.request.urlretrieve(manifest['snapshot_url'], temporary)
    temporary.replace(archive)
with archive.open('rb') as stream:
    actual = hashlib.file_digest(stream, 'sha256').hexdigest()
if actual != manifest['snapshot_sha256']:
    raise SystemExit('Simple English snapshot identity differs; review a new version before import.')
source = manifest['source']
wanted = set(manifest['headwords'])
entries = {}
for line in gzip.open(archive, 'rt', encoding='utf-8'):
    raw = json.loads(line)
    word = raw.get('word')
    if raw.get('lang_code') != 'en' or word not in wanted:
        continue
    normalized = unicodedata.normalize('NFKC', word).lower()
    identifier = 'simple:en:' + urllib.parse.quote(normalized, safe='-_.~')
    entry = entries.setdefault(word, dict(id=identifier, source_id=source['id'],
        language='en', headword=word, ipa=[], forms=[], senses=[], etymology=None,
        related=[], original_url='https://simple.wiktionary.org/w/index.php?title=' +
        urllib.parse.quote(word, safe='') + '&action=history', pronunciations=[]))
    for sound in raw.get('sounds', []):
        if sound.get('ipa') and sound['ipa'] not in entry['ipa']:
            entry['ipa'].append(sound['ipa'])
    for form in raw.get('forms', []):
        if form.get('form') and form['form'] not in entry['forms']:
            entry['forms'].append(form['form'])
    for sense in raw.get('senses', []):
        gloss = '; '.join(sense.get('glosses', [])).strip()
        if not gloss:
            continue
        pos = raw.get('pos', 'unknown')
        fingerprint = hashlib.sha256((pos + '\0' + gloss).encode()).hexdigest()[:24]
        sense_id = identifier + ':' + fingerprint
        if any(s['id'] == sense_id for s in entry['senses']):
            continue
        entry['senses'].append(dict(id=sense_id, part_of_speech=pos,
            definition_en=gloss, definition_zh='', examples=[],
            usage=' · '.join(sense.get('tags', []) + sense.get('raw_tags', [])) or None))
missing = wanted - {word for word, entry in entries.items() if entry['senses']}
if missing:
    raise SystemExit('Supplement has no definitions for: ' + ', '.join(sorted(missing)))
for entry in entries.values():
    entry['ipa'] = ' · '.join(entry['ipa'])
package = dict(schema_version=1, source=source, entries=[entries[w] for w in manifest['headwords']])
(root / 'data/supplement.json').write_text(json.dumps(package, ensure_ascii=False, separators=(',', ':')) + '\n', encoding='utf-8')
starter_path = root / 'data/starter.json'
starter = json.loads(starter_path.read_text(encoding='utf-8'))
starter['entries'] = [entry for entry in starter['entries'] if entry['source_id'] != source['id']] + package['entries']
starter['additional_sources'] = [s for s in starter.get('additional_sources', []) if s['id'] != source['id']] + [source]
starter_path.write_text(json.dumps(starter, ensure_ascii=False, separators=(',', ':')) + '\n', encoding='utf-8')
print('Supplemented', len(package['entries']), 'common headwords;', len(starter['entries']), 'starter entries.')
