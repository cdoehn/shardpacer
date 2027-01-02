"""Erzeugt die Leseansichten aus dem SpecRoad-Dokument und beiden Planexporten."""
import argparse
from collections import defaultdict
from hashlib import sha256
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import xml.etree.ElementTree as ET


def node(parent, tag, text=None, **attrs):
    result = ET.SubElement(parent, tag, attrs)
    result.text = text
    return result


def link(parent, text, target):
    return node(parent, 'a', text, href=target)


def short_anchor(label):
    return label.lower().replace('.', '-')


def display_order(label):
    return [int(part) if part.isdecimal() else part for part in re.split(r'(\d+)', label)]


def native_anchor(identifier):
    return 'artifact-' + identifier.encode().hex()


def links(parent, items):
    for index, (label, target) in enumerate(items):
        a = link(parent, label, target)
        if index + 1 < len(items):
            a.tail = ' · '


class Page(HTMLParser):
    void = {'area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr'}

    def __init__(self, content):
        super().__init__(convert_charrefs=True)
        self.tree = ET.TreeBuilder()
        self.feed(content)
        self.close()
        self.root = self.tree.close()

    def handle_starttag(self, tag, attrs):
        self.tree.start(tag, {k: v or '' for k, v in attrs})
        if tag in self.void:
            self.tree.end(tag)

    def handle_endtag(self, tag):
        if tag not in self.void:
            self.tree.end(tag)

    def handle_data(self, data):
        self.tree.data(data)


# Alle Ressourcen bleiben lokal. Der native Export liefert die CSP und den fachlichen Inhalt.
STYLE = """
:root{color-scheme:light;--text:#182831;--sub:#485e68;--link:#07585b;--line:#cbd8d9;--paper:#fff}
*{box-sizing:border-box}html{scroll-padding-top:1.2rem}body{max-width:none;margin:0;padding:0;background:#f5f8f7;color:var(--text);font:1rem/1.58 system-ui,sans-serif}
.frame{max-width:84rem;margin:auto;padding:2rem clamp(1rem,3vw,3rem) 4rem}.layout{display:grid;grid-template-columns:minmax(12rem,17rem) minmax(0,1fr);gap:clamp(1.2rem,4vw,4rem);align-items:start}
nav{position:sticky;top:1rem;max-height:92vh;overflow:auto;padding-right:.8rem}nav ol,nav ul{padding-left:1.3rem}nav li{margin:.48rem 0}main{min-width:0;background:var(--paper);border:1px solid var(--line);border-radius:.5rem;padding:clamp(1rem,3vw,2.4rem)}
h1,h2,h3,h4,h5,h6{line-height:1.25;color:#162e35}h1{font-size:clamp(1.8rem,4vw,2.7rem);margin:.2em 0 .45em}h2{font-size:1.55rem;padding-top:1em}h3{font-size:1.25rem}h4,h5,h6{font-size:1.08rem}
a{color:var(--link);text-underline-offset:.18em}a:focus-visible,summary:focus-visible{outline:3px solid #cb8000;outline-offset:3px}
p,li{overflow-wrap:anywhere}p{white-space:normal}li{margin:.28rem 0}.requirement{margin:.85rem 0;padding:.1rem 1rem .7rem;border-left:.23rem solid #257371;background:#f4f8f7}
.requirement h3,.requirement h4,.requirement h5,.requirement h6{margin:.65rem 0 .35rem}.requirement p{margin:.3rem 0}.key{font-family:ui-monospace,monospace;font-size:.88em;font-weight:650;white-space:nowrap}.trace,.meta,.state{font-size:.88rem;color:var(--sub)}
nav h2{padding:0;font-size:1.05rem}summary{cursor:pointer;font-weight:650}table{border-collapse:collapse;display:block;max-width:100%;overflow:auto}td,th{border:1px solid var(--line);padding:.38rem .55rem;vertical-align:top}
.register{margin:1rem 0 1.5rem}.register caption{font-size:1.12rem;font-weight:650;text-align:left;padding:.4rem 0}.register td{overflow-wrap:anywhere}
pre{overflow:auto;white-space:pre;background:#f2f5f6;padding:1rem;border-radius:.3rem}code{font:0.91em ui-monospace,monospace}footer{margin-top:2rem;color:var(--sub)}
.skip{position:absolute;left:-10000px}.skip:focus{position:static}.phase{padding:0 0 .5rem}.state{margin-left:.5rem}.testcase:target,.requirement:target,:target+h2,:target+h3{outline:2px solid #c88122;outline-offset:3px}
@media(max-width:52rem){.layout{display:block}nav{position:static;max-height:none;padding:0 0 .8rem}nav details:not([open]){margin-bottom:.5rem}.frame{padding-top:1rem}main{padding:1rem}}
@media(max-width:42rem){.register caption,.register tbody,.register tr,.register td{display:block}.register thead{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}.register tr{border-top:1px solid var(--line);padding:.45rem 0}.register td{border:0;padding:.15rem 0}.register td::before{content:attr(data-label);display:block;font-size:.8rem;color:var(--sub);font-weight:650}}
@media print{body{background:white;color:black}.layout{display:block}nav,.skip{display:none}.frame,main{padding:0;border:0}h2,h3,h4{break-after:avoid}.requirement{break-inside:avoid}a{color:inherit}}
"""


def layout(root, title, lead):
    root.set('lang', 'de')
    head = root.find('head')
    node(head, 'meta', name='viewport', content='width=device-width,initial-scale=1')
    node(head, 'style', STYLE)
    body = root.find('body')
    body.clear()
    link(body, 'Zum Inhalt', '#inhalt').set('class', 'skip')
    frame = node(body, 'div', **{'class': 'frame'})
    header = node(frame, 'header')
    node(header, 'h1', title)
    node(header, 'p', lead, **{'class': 'meta'})
    columns = node(frame, 'div', **{'class': 'layout'})
    nav = node(columns, 'nav', **{'aria-label': 'Inhaltsverzeichnis'})
    content = node(columns, 'main', id='inhalt')
    return nav, content, node(frame, 'footer')


def add_key_links(parent, known):
    pattern = re.compile(r'(?<![\w-])SP-(?:Z-)?\d{2}(?:\.\d{2})?(?=$|[^\w.-]|\.(?:\s|$))')
    def split(element, child, value):
        if not value:
            return
        matches = [m for m in pattern.finditer(value) if m[0] in known]
        if not matches:
            return
        index = 0 if child is None else list(element).index(child)+1
        if child is None:
            element.text = value[:matches[0].start()]
        else:
            child.tail = value[:matches[0].start()]
        for n, match in enumerate(matches):
            key = match[0]
            a = ET.Element('a', {'class':'key','href':'#'+short_anchor(key)})
            a.text = key
            a.tail = value[match.end():matches[n+1].start() if n+1<len(matches) else len(value)]
            element.insert(index+n, a)
    for element in reversed(list(parent.iter())):
        if element.tag in ('a','pre','code','style'):
            continue
        children = list(element)
        split(element, None, element.text)
        for child in children:
            split(element, child, child.tail)


def register_table(table, query, records, incoming, reviews):
    rows = table.findall('./tbody/tr')
    if not rows:
        return
    fields = query['payload']['query']['select']
    if not fields or fields[0] != '/display_id':
        return
    entries = [records.get(''.join(row[0].itertext())) for row in rows]
    folders = {'goal':'goals', 'term':'terms', 'risk':'risks', 'interface':'interfaces', 'issue':'issues', 'release':'releases'}
    if not all(entry and entry['artifact_type'] in folders for entry in entries):
        return
    table.set('class', 'register')
    caption = ET.Element('caption')
    caption.text = query['title']
    table.insert(0, caption)
    header = table.find('./thead/tr')
    header.remove(header[0])
    related = [incoming.get(entry['id'], []) for entry in entries]
    kinds = {key.split('-', 1)[0] for group in related for key in group}
    if kinds:
        heading = 'Abnahmefälle' if kinds == {'AK'} else 'Anforderungen'
        if len(kinds) > 1:
            heading = 'Anforderungen und Abnahmefälle'
        node(header, 'th', heading, scope='col')
    for cell in header:
        cell.set('scope', 'col')
    for row, entry, neighbours in zip(rows, entries, related):
        identifier = row[0]
        row.remove(identifier)
        cell = row[0]
        cell.clear()
        for marker in list(identifier):
            if marker.tag == 'a' and marker.get('id'):
                marker.tail = None
                cell.append(marker)
        short = entry['display_id']
        row.set('id', short_anchor(short))
        link(cell, short, '../spec/'+folders[entry['artifact_type']]+'/'+entry['id']+'.json')
        if kinds:
            links(node(row, 'td'), [(key, '#'+short_anchor(key)) for key in sorted(neighbours,key=display_order)])
        if entry['artifact_type'] == 'interface':
            endpoints = [records[entry[key]] for key in ('source_component', 'target_component')]
            endpoints_cell = node(row[1], 'p', **{'class':'trace'})
            links(endpoints_cell, [(r['title'], '../spec/components/'+r['id']+'.json') for r in endpoints])
        elif entry['artifact_type'] == 'release':
            show_review(row[1], entry, reviews)
        for heading, value in zip(header, row):
            value.set('data-label', ''.join(heading.itertext()))


def review_index(records, hashes, selected_evidence=None):
    pairs = defaultdict(list)
    for evidence in records.values():
        if evidence['artifact_type'] != 'evidence' or evidence.get('producer', {}).get('producer_type') != 'ai':
            continue
        info = evidence['environment']
        if 'relation_id' not in info:
            continue
        bindings = evidence['subjects']
        contracts = [records[b['artifact_id']] for b in bindings if records[b['artifact_id']].get('method') == 'review']
        if len(contracts) != 1:
            continue
        contract = contracts[0]
        req = records[contract['subjects'][0]]
        test = records[evidence['run_context']['test_id']]
        current = evidence.get('result') == 'passed' and (selected_evidence is None or evidence['id'] in selected_evidence)
        current = current and all(b['revision'] == records[b['artifact_id']]['revision']
                      and b['artifact_sha256'] == hashes[b['artifact_id']] for b in bindings)
        current = current and any(edge['relation_id'] == info['relation_id'] and edge['type'] == 'verified_by'
                                  and edge['target'] == test['id'] for edge in req['relations'])
        gate = info.get('freigaberegel')
        if gate:
            current = (current and hashes.get(gate['id']) == gate['sha256']
                       and records[gate['id']]['revision'] == gate['revision']
                       and hashes.get(gate['konfiguration']) == gate['konfiguration_sha256']
                       and all(hashes.get(k) == v for k, v in gate.get('fachbereiche_sha256', {}).items())
                       and any(edge['relation_id'] == gate['relation_id'] and edge['type'] == 'references'
                               and edge['target'] == gate['id'] for edge in test['relations']))
        pairs[req['id'], test['id']].append((current, evidence))
    by_record = defaultdict(list)
    for (req, test), entries in pairs.items():
        entries.sort(key=lambda item: (item[0], item[1]['produced_at'], item[1]['id']), reverse=True)
        current, evidence = entries[0]
        review = (records[req]['display_id'], records[test]['display_id'], evidence, current,
                  [older for _, older in entries[1:]])
        by_record[req].append(review)
        by_record[test].append(review)
        if gate := evidence['environment'].get('freigaberegel'):
            by_record[gate['id']].append(review)
    for group in by_record.values():
        group.sort(key=lambda row: (display_order(row[0]), display_order(row[1])))
    return by_record


def review_anchor(req, test):
    return 'fachreview-' + short_anchor(req) + '-' + short_anchor(test)


def show_review(parent, record, reviews):
    entries = reviews.get(record['id'], ())
    older_count = sum(not entry[3] for entry in entries)
    if older_count:
        archive = node(parent, 'details')
        node(archive, 'summary', f'KI-Fachreviews früherer Fassungen ({older_count})')
    for req, test, evidence, current, history in entries:
        paragraph = node(parent if current else archive, 'p', **{'class': 'trace'})
        if record['artifact_type'] == 'test':
            paragraph.set('id', review_anchor(req, test))
        info = evidence['environment']
        label = info['urteil'] if current else 'KI-Fachreview einer früheren Fassung'
        link(paragraph, label + ' · ' + req + ' / ' + test, '../spec/evidence/' + evidence['id'] + '.json').tail = (
            ' · ' + evidence['producer']['producer_id'] + '. ' + info['begruendung']
            + (' ' + info['grundlage'] if info.get('grundlage') else '')
            + ' Menschliche Beziehungsbestätigung bei Erfassung offen.'
        )
        if gate := info.get('freigaberegel'):
            link(paragraph, ' Freigaberegel ' + gate['display_id'],
                 'ShardPacer.html#' + short_anchor(gate['display_id']))
            link(paragraph, ' · Schritt ' + gate['planschritt'],
                 'ShardPacer-Implementierungsplan.html#phase-' + short_anchor(gate['planschritt']))
        if probe := info.get('referenzprobe'):
            path = Path(probe['pfad'])
            if path.parent == Path('reviews') and path.suffix == '.json':
                link(paragraph, ' Technische Referenzprobe', '../' + path.as_posix())
        for source in info.get('werkzeugdokumentation', []):
            link(paragraph, ' · ' + source['titel'], source['url'])
        for older in history:
            date = older['produced_at'].replace('T', ' ').replace('Z', ' UTC')
            link(paragraph, ' Früherer Nachweis vom ' + date, '../spec/evidence/' + older['id'] + '.json')


def review_overview(main, menu, tests, reviews):
    groups = defaultdict(list)
    for test in tests.values():
        for req, case, evidence, current, _ in reviews.get(test['id'], ()):
            if current:
                groups[evidence['environment'].get('thema', 'Weitere Fachreviews')].append((req, case))
    title = 'Fachreviews zur ShardPacer-Spezifikation'
    link(node(menu, 'li'), title, '#fachreviews')
    section = node(main, 'section', id='fachreviews')
    node(section, 'h2', title)
    node(section, 'p', 'Fachreviews bewerten die Zuordnung von Anforderungen zu Abnahmefällen. '
         'Die zugehörigen R-Schritte prüfen das Produkt. Die Übergabe für v1.0.8 steht im '
         'Nachtrag zu 107-16.C.')
    if not groups:
        node(section, 'p', 'Für den aktuellen Stand liegt noch kein bestandenes Fachreview vor.')
        return
    table = node(section, 'table')
    head = node(node(table, 'thead'), 'tr')
    node(head, 'th', 'Thema', scope='col')
    node(head, 'th', 'Anforderung und Abnahmefall', scope='col')
    body = node(table, 'tbody')
    for topic, pairs in sorted(groups.items()):
        row = node(body, 'tr')
        node(row, 'th', topic, scope='row')
        links(node(row, 'td'), [(req + ' / ' + case, '#' + review_anchor(req, case)) for req, case
                                in sorted(pairs, key=lambda pair: (display_order(pair[0]), display_order(pair[1])))])
    link(node(section, 'p'), 'Geprüfte Fassungen und Laufkennungen', '../fachreview-auswertung.json')


def current_review_evidence(project, records):
    result_path = project / 'fachreview-auswertung.json'
    if not result_path.is_file():
        return None
    evaluation = json.loads(result_path.read_bytes())
    subject = evaluation['evaluated_subject']
    # Für diese SpecRoad-Projektion bestehen alle Werte aus Texten und ganzzahligen Dateigrößen.
    projection = {key: subject[key] for key in ('subject_id', 'manifest')}
    encoded = json.dumps(projection, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode('utf-8')
    if sha256(encoded).hexdigest() != subject['state_sha256']:
        return None
    project_root = project.resolve()
    for entry in subject['manifest']:
        path = (project_root / entry['logical_path']).resolve()
        if not path.is_relative_to(project_root) or not path.is_file():
            return None
        raw = path.read_bytes()
        if len(raw) != entry['size'] or sha256(raw).hexdigest() != entry['sha256']:
            return None

    selected = {
        (run['subject_artifact_id'], run['contract_id'], run['test_id'], run['check_id'], run_id)
        for run in evaluation['required_runs'] for run_id in run['run_ids']
    }
    evidence_ids = set()
    for evidence in records.values():
        if evidence['artifact_type'] != 'evidence' or evidence.get('result') != 'passed':
            continue
        context = evidence.get('run_context', {})
        if (context.get('subject_state_sha256') != subject['state_sha256']
                or context.get('subject_id') != subject['subject_id']):
            continue
        for binding in evidence['subjects']:
            contract = records[binding['artifact_id']]
            if contract.get('method') == 'review' and any(
                (req, contract['id'], context['test_id'], context['check_id'], context['run_id']) in selected
                for req in contract['subjects']
            ):
                evidence_ids.add(evidence['id'])
    return evidence_ids


def review_coverage(main, menu, records, plans, reviews, evidence_ids):
    releases = sorted((r for r in records.values() if r['artifact_type'] == 'release'),
                      key=lambda r: display_order(r.get('display_id', '')))
    for release in releases:
        match = re.fullmatch(r'SP-V-(\d+(?:\.\d+)*)', release.get('display_id', ''))
        if match:
            number = match[1]
            version = number if '.' in number else int(number)
            release_review_coverage(main, menu, records, plans, reviews, evidence_ids, release, version)


def release_review_coverage(main, menu, records, plans, reviews, evidence_ids, release, version):
    title = f'Fachreview-Abdeckung für Version {version}'
    anchor = short_anchor(f'reviewabdeckung-v{version}')
    link(node(menu, 'li'), title, '#' + anchor)
    section = node(main, 'section', id=anchor)
    node(section, 'h2', title)
    if evidence_ids is None:
        node(section, 'p', 'Für diesen Quellenstand ist keine passende Fachreview-Auswertung verfügbar.')
        return

    def links_to(record, kind, target):
        return any(e['type'] == kind and e['target'] == target for e in record['relations'])

    requirements = {
        r['id']: r for r in records.values()
        if r['artifact_type'] == 'requirement' and links_to(r, 'scheduled_for', release['id'])
    }
    # Die Freigabe des Updates umfasst auch die bisherigen V1-Abnahmen.
    releases = {release['id']}
    if version in ('1.1.0', '1.2.0', '1.2.1', '1.3.0', '1.4.0', '1.5.0', '1.5.1', '1.6.0'):
        included = {'SP-V-01', 'SP-V-02', 'SP-V-03', 'SP-V-1.0.7', 'SP-V-1.0.8'}
        if version == '1.6.0':
            included.add('SP-V-1.5.1')
        if version in ('1.5.1', '1.6.0'):
            included.add('SP-V-1.5.0')
        if version in ('1.5.0', '1.5.1', '1.6.0'):
            included.add('SP-V-1.4.0')
        if version in ('1.4.0', '1.5.0', '1.5.1', '1.6.0'):
            included.add('SP-V-1.3.0')
        if version in ('1.3.0', '1.4.0', '1.5.0', '1.5.1', '1.6.0'):
            included.update({'SP-V-1.1.0', 'SP-V-1.2.1'})
        releases.update(r['id'] for r in records.values() if r.get('display_id') in included)
    if version == '1.0.8':
        releases.add(next(r['id'] for r in records.values() if r.get('display_id')=='SP-V-1.0.7'))
    if version in ('1.0.7', '1.0.8'):
        releases.add(next(r['id'] for r in records.values() if r.get('display_id')=='SP-V-01'))
    entries = [r for plan in plans.values() for r in plan['records']]
    steps = {r['id'] for r in entries if r.get('entry_kind') == 'step'
             and any(e['target'] in releases and e['type'] in ('scheduled_for', 'references')
                     for e in r['relations'])}
    cases = {
        e['target'] for r in entries if r.get('phase') == 'R' and r['parent_id'] in steps
        for e in r['relations'] if e['type'] == 'references' and e['target'] in records
        and records[e['target']]['artifact_type'] == 'test'
    }
    direct = {(req, e['target']) for req, r in requirements.items() for e in r['relations']
              if e['type'] == 'verified_by' and e['target'] in cases}
    reviewed = {
        (req, evidence['run_context']['test_id'])
        for req in requirements for _, _, evidence, current, _ in reviews.get(req, ())
        if current and evidence['id'] in evidence_ids
    } & direct
    missing = direct - reviewed
    seen_requirements = {req for req, _ in reviewed}
    seen_cases = {case for _, case in reviewed}
    measures = [
        ('Direkte Zuordnungen von Anforderung zu Abnahmefall', len(reviewed), len(direct)),
        ('Anforderungen mit mindestens einer begutachteten Zuordnung', len(seen_requirements), len(requirements)),
        ('Anforderungen mit allen Zuordnungen begutachtet', len(seen_requirements - {req for req, _ in missing}), len(requirements)),
        ('Abnahmefälle mit mindestens einer begutachteten Zuordnung', len(seen_cases), len(cases)),
        ('Abnahmefälle mit allen Zuordnungen begutachtet', len(seen_cases - {case for _, case in missing}), len(cases)),
    ]
    node(section, 'p', 'Eine Zuordnung zählt einmal, wenn für die direkte verified_by-Beziehung ein '
         'bestandener KI-Fachnachweis zur aktuellen Fassung im ausgewählten SpecRoad-Lauf vorliegt. '
         f'Der Umfang folgt den für V{version} eingeplanten Anforderungen und den Abnahmen ihrer R-Schritte. '
         'Die Produktabnahmen erfolgen bei der Implementierung.')
    def table_for(columns):
        table = node(section, 'table')
        head = node(node(table, 'thead'), 'tr')
        for label in columns:
            node(head, 'th', label, scope='col')
        return node(table, 'tbody')

    def percent(count, total):
        return (f'{100 * count / total:.1f}'.replace('.', ',') + ' %') if total else '–'

    body = table_for(['Umfang', 'Begutachtet', 'Gesamt', 'Offen', 'Anteil'])
    for label, count, total in measures:
        row = node(body, 'tr')
        node(row, 'th', label, scope='row')
        for value in (str(count), str(total), str(total - count), percent(count, total)):
            node(row, 'td', value)

    node(section, 'h3', 'Direkte Zuordnungen je Fachbereich')
    body = table_for(['Fachbereich', 'Begutachtet', 'Gesamt', 'Offen', 'Anteil'])
    for group in sorted((r for r in records.values() if r['artifact_type'] == 'capability'), key=lambda r: r['title']):
        subjects = {req for req, r in requirements.items() if links_to(r, 'refines', group['id'])}
        if not subjects:
            continue
        total = sum(req in subjects for req, _ in direct)
        count = sum(req in subjects for req, _ in reviewed)
        row = node(body, 'tr')
        node(row, 'th', group['title'], scope='row')
        for value in (str(count), str(total), str(total - count), percent(count, total)):
            node(row, 'td', value)
    link(node(section, 'p'), 'Einzelne Reviewurteile und Nachweise', '#fachreviews')


def document_view(root, records, plans, reviews, evidence_ids=None):
    reqs = {k:v for k,v in records.items() if v['artifact_type']=='requirement'}
    tests = {k:v for k,v in records.items() if v['artifact_type']=='test'}
    steps = defaultdict(list)
    for filename, plan in plans.items():
        for row in plan['records']:
            if row.get('entry_kind')=='step':
                for binding in row['requirement_bindings']:
                    label = row['display_id']
                    steps[binding['requirement_id']].append((label, filename+'#schritt-'+label))
    lookup = {native_anchor(k):v for k,v in records.items()}
    incoming = defaultdict(list)
    trace_labels = {'addresses':'Produktziel', 'mitigates':'Umsetzungsrisiko', 'allocated_to':'Zuständigkeit'}
    for record in [*reqs.values(), *tests.values()]:
        for edge in record['relations']:
            if edge['type'] in trace_labels or (edge['type']=='references' and records[edge['target']]['artifact_type']=='term'):
                incoming[edge['target']].append(record['display_id'])
    blocks = list(root.find('body'))
    nav, main, foot = layout(root, 'ShardPacer – Spezifikation', f'{len(reqs)} Anforderungen · {len(tests)} geplante Abnahmekriterien')
    node(nav, 'h2', 'Inhalt')
    menu = node(nav, 'ol')
    for filename, plan in plans.items():
        link(node(nav, 'p'), plan['records'][0]['title'], filename)
    meta = node(foot, 'details')
    node(meta,'summary','SpecRoad-Exportdaten')
    known = {r['display_id'] for r in records.values() if r['artifact_type'] in ('requirement', 'goal')}
    cases_seen = set()
    requirements_seen = set()
    for index, block in enumerate(blocks):
        preceding = lookup.get(blocks[index - 1].get('id'), {}) if index else {}
        if block.tag=='p':
            # SpecRoad emits an empty query as an anchor followed by a standalone paragraph.
            if block.text == 'No matching artifacts.' and preceding.get('title') == 'Offene Entscheidungsfragen aus dem Issue-Register':
                block.text = 'Keine offenen Implementierungsentscheidungen.'
                main.append(block)
            else:
                meta.append(block)
            continue
        marker = next((a for a in block.iter('a') if a.get('id') in lookup),None)
        r = lookup[marker.get('id')] if marker is not None else None
        if block.tag=='table' and preceding.get('block_kind')=='query':
            r = preceding
        if r and r['artifact_type']=='document':
            main.append(marker)
            continue
        main.append(block)
        if not r:
            continue
        typ = r['artifact_type']
        if typ=='section' and block.find('h2') is not None:
            link(node(menu,'li'), r['title'], '#'+native_anchor(r['id']))
            if r['title']=='Beschlüsse für v1.0.7':
                block.set('id','beschluesse-v1-0-7')
                contents = node(block,'ol')
                for edge in sorted(r['relations'],key=lambda item:item.get('position',0)):
                    if edge['type']=='contains':
                        child = records[edge['target']]
                        link(node(contents,'li'),child['title'].partition(' · ')[2],
                             '#'+native_anchor(child['id']))
            for edge in r['relations']:
                child = records[edge['target']]
                if child.get('block_kind')=='query' and 'term' in child['payload']['query']['filters'].get('type',[]):
                    block.set('id','fachregister')
        elif typ=='content_block' and r.get('title')=='Text · Akzeptanzkriterien und Testszenarien':
            for ordered in block.iter('ol'):
                for idx,li in enumerate(ordered.findall('li'),int(ordered.get('start','1'))):
                    d=f'AK-{idx:02}'
                    assert d not in cases_seen
                    cases_seen.add(d)
                    li.set('id',short_anchor(d));li.set('class','testcase')
                    case = next(test for test in tests.values() if test['display_id'] == d)
                    show_review(li, case, reviews)
        elif typ=='requirement':
            if r['id'] in requirements_seen:
                raise ValueError(f"Doppelte Anforderung im Dokumentexport: {r['display_id']}")
            requirements_seen.add(r['id'])
            label=r['display_id']; block.set('id',short_anchor(label));block.set('class','requirement')
            heading=next(c for c in block if re.fullmatch('h[1-6]',c.tag))
            heading.text=label+' · '+r['title']
            show_review(block, r, reviews)
            for p in list(block.findall('p')):
                if p.text and p.text.startswith(('artifact_type:', 'revision:')):
                    block.remove(p)
                elif p.text and p.text.startswith('normative_force:'):
                    p.text=p.text.split(':',1)[1].strip()
                    p.set('class','meta')
                    releases = [records[e['target']] for e in r['relations']
                                if e['type']=='scheduled_for' and records[e['target']]['artifact_type']=='release']
                    if releases:
                        p.text += ' · '
                        links(p,[(release['name'],'#'+short_anchor(release['display_id'])) for release in releases])
            evidence=[tests[e['target']]['display_id'] for e in r['relations'] if e['type']=='verified_by']
            trace=node(block,'p', **{'class':'trace'})
            trace.text='Abnahme '
            links(trace,[(k,'#'+short_anchor(k)) for k in sorted(evidence,key=display_order)])
            step_links=node(block,'p', **{'class':'trace'});step_links.text='Umsetzung '
            links(step_links,steps[r['id']])
            for relation, label_text in trace_labels.items():
                targets = [records[e['target']] for e in r['relations'] if e['type']==relation]
                if targets:
                    paragraph = node(block,'p', **{'class':'trace'})
                    paragraph.text = label_text+' '
                    links(paragraph, [(t['display_id'], '../spec/components/'+t['id']+'.json'
                                      if t['artifact_type']=='component' else '#'+short_anchor(t['display_id'])) for t in targets])
            for decision in records.values():
                if decision['artifact_type']=='decision' and any(e['type']=='constrains' and e['target']==r['id'] for e in decision['relations']):
                    audit=node(block,'p', **{'class':'trace'})
                    audit.text='Entscheidung '
                    link(audit,decision['display_id'],'../spec/decisions/'+decision['id']+'.json')
            later = [test for test in tests.values() if any(e['type']=='references' and e['target']==r['id']
                      for e in test['relations'])]
            if later:
                paragraph = node(block, 'p', **{'class': 'trace'})
                paragraph.text = 'Ergänzende Regression in einer späteren Produktversion '
                links(paragraph, [(test['display_id'], '#'+short_anchor(test['display_id'])) for test in later])
            continue
        if typ=='content_block' and r.get('block_kind')=='query':
            for table in block.iter('table'):
                register_table(table,r,records,incoming,reviews)
        if r.get('title') == 'Text · Kommandozeile (CLI)':
            for item in block.iter('code'):
                if re.fullmatch(r'https://github\.com/cdoehn/specroad/releases/tag/v[\w.-]+', item.text or ''):
                    url = item.text
                    item.tag = 'a'
                    item.set('href', url)
                    item.text = 'SpecRoad '+url.rsplit('/', 1)[1].removeprefix('v')+' auf GitHub'
        add_key_links(block,known)
    if missing := reqs.keys() - requirements_seen:
        labels = sorted((reqs[key]['display_id'] for key in missing), key=display_order)
        raise ValueError('Fehlende Anforderungen im Dokumentexport: ' + ', '.join(labels))
    assert cases_seen=={r['display_id'] for r in tests.values()}
    review_coverage(main, menu, records, plans, reviews, evidence_ids)
    review_overview(main, menu, tests, reviews)
    return root


def plan_view(records, data, reviews, plans):
    root=ET.Element('html');head=node(root,'head');node(head,'meta',charset='utf-8')
    node(head,'meta',**{'http-equiv':'Content-Security-Policy','content':"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"})
    node(head,'meta',name='specroad-plan-id',content=data['plan_id'])
    node(head,'meta',name='specroad-plan-sha256',content=data['source_sha256'])
    title=data['records'][0]['title'];node(head,'title',title);node(root,'body')
    byid={r['id']:r for r in data['records']}
    children=[r for r in byid.values() if r.get('entry_kind')=='commit' and r.get('required')]
    done=sum(1 for r in children if r['implemented'])
    nav,main,foot=layout(root,title,f'{done} von {len(children)} W/R/C-Teilaufgaben erledigt')
    node(nav,'h2','Inhalt',id='nav-title');menu=node(nav,'ol')
    link(node(nav,'p'),'Produktspezifikation','ShardPacer.html')
    for filename, other in plans.items():
        if other is not data:
            link(node(nav,'p'),other['records'][0]['title'],filename)
    steps_for=defaultdict(list)
    for step in byid.values():
        if step.get('entry_kind')=='step':
            for binding in step['requirement_bindings']:
                steps_for[binding['requirement_id']].append(step)
    request_records={r['id']:r for r in records.values() if r['artifact_type']=='requirement'}
    local = set(steps_for) | {e['target'] for r in byid.values() if r.get('phase')=='R'
                              for e in r['relations'] if e['type']=='references'}
    maps={f: ('' if f in local else 'ShardPacer.html')+'#'+short_anchor(r['display_id'])
          for f,r in records.items() if r['artifact_type'] in ('requirement','test','release')}
    maps.update({p['plan_id']: filename for filename, p in plans.items()})
    def phase_id(r):
        return ('schritt-'+r['display_id']) if r.get('entry_kind')=='step' else ('phase-'+short_anchor(r['display_id']))
    def href(path):
        stem=Path(path).stem
        if stem in maps:return maps[stem]
        if stem in byid:return '#'+phase_id(byid[stem])
        if path.startswith('../issues/') or path.startswith('../decisions/'):return '../spec/'+path[3:]
        if path == '../documents/SP-DOC-7Y83HF8RKFKTQ5B7GM467H5GNF.json':return 'ShardPacer.html'
        if path.startswith('../../../'):return path[3:]
        raise ValueError(f'Unbekannter Planverweis {path}')
    def inline(el,s):
        pat=r'\[([^\]]+)\]\(([^\s)]+)\)|\*\*(.+?)\*\*|`([^`]+)`| {2,}(?=\n)'
        prior=None;end=0
        for match in re.finditer(pat,s):
            t=s[end:match.start()]
            if prior is None:el.text=(el.text or '')+t
            else:prior.tail=t
            if match[1]:prior=link(el,match[1],href(match[2]))
            elif match[3]:prior=node(el,'strong',match[3])
            elif match[4] is not None:prior=node(el,'code',match[4])
            else:prior=node(el,'br')
            end=match.end()
        if prior is None:el.text=(el.text or '')+s[end:]
        else:prior.tail=s[end:]
    owners={}
    containers={}
    for entry in data['records']:
        label=entry['display_id'];kind=entry.get('entry_kind')
        if kind is None:
            box=node(main,'section',id='vorgehen');node(box,'h2','Ziel und Vorgehen')
        elif kind=='step':
            box=node(main,'section',id=phase_id(entry));node(box,'h2',label+' · '+entry['title'])
            link(node(menu,'li'),label+' · '+entry['title'],'#'+phase_id(entry))
        else:
            box=node(containers[entry['parent_id']],'section',id=phase_id(entry),**{'class':'phase','data-phase':label})
            heading=node(box,'h3',label+' · '+entry['title'])
            node(heading,'span','Erledigt' if entry['implemented'] else 'Offen',**{'class':'state'})
        containers[entry['id']]=box
        for paragraph in entry['description'].strip().split('\n\n'):
            if paragraph.strip():inline(node(box,'p'),paragraph.strip())
        if entry.get('prerequisites'):
            par=node(box,'p',**{'class':'trace'});par.text='Benötigt '
            deps=[byid[v['entry_id']] for v in entry['prerequisites']]
            links(par,[(r['display_id'],'#'+phase_id(r)) for r in deps])
        if entry.get('phase')=='R':
            shown={a.get('href') for a in box.iter('a')}
            extra=[]
            for edge in entry['relations']:
                test=records.get(edge['target'])
                if edge['type']!='references' or not test or test['artifact_type']!='test':
                    continue
                n=test['display_id']
                if n in owners: raise ValueError('Mehrfache R-Zuordnung für '+n)
                owners[n]=entry
                target='#'+short_anchor(n)
                if target not in shown:
                    extra.append((n,target))
            if extra:
                par=node(box,'p',**{'class':'trace'});par.text='Abnahme '
                links(par,extra)
    registry=node(main,'section',id='anforderungen')
    node(registry,'h2','Anforderungen')
    link(node(menu,'li'),'Anforderungen','#anforderungen')
    families=defaultdict(list)
    for r in sorted(request_records.values(),key=lambda v:v['display_id']):
        if r['id'] not in steps_for:
            continue
        group=next(records[e['target']]['title'] for e in r['relations'] if e['type']=='refines' and records[e['target']]['artifact_type']=='capability')
        families[group].append(r)
    for group,items in families.items():
        section=node(registry,'section')
        node(section,'h3',group)
        for r in items:
            k=r['display_id'];entry=node(section,'article',id=short_anchor(k), **{'class':'requirement'})
            node(entry,'h4',k+' · '+r['title']);node(entry,'p',r['statement'])
            trace=node(entry,'p', **{'class':'trace'})
            dest=[('Spezifikation','ShardPacer.html#'+short_anchor(k))]
            dest.extend(('Schritt '+step['display_id'],'#'+phase_id(step)) for step in steps_for[r['id']])
            for e in r['relations']:
                if e['type']=='verified_by':
                    ak=records[e['target']]['display_id'];dest.append((ak,maps[e['target']]))
            links(trace,dest)
    appendix=node(main,'section',id='abnahmekriterien');node(appendix,'h2','Abnahmekriterien und verantwortliche Schritte')
    link(node(menu,'li'),'Abnahmekriterien','#abnahmekriterien')
    for test in sorted((r for r in records.values() if r['artifact_type']=='test'),key=lambda x:display_order(x['display_id'])):
        if test['display_id'] not in owners:
            continue
        k=test['display_id'];s=node(appendix,'section',id=short_anchor(k));node(s,'h3',test['title'])
        inline(node(s,'p'),test['oracle'])
        show_review(s, test, reviews)
        par=node(s,'p',**{'class':'trace'});par.text='Verantwortlich ';link(par,owners[k]['display_id'],'#'+phase_id(owners[k]))
        sources=[r['display_id'] for r in request_records.values() if any(e['type']=='verified_by' and e['target']==test['id'] for e in r['relations'])]
        par=node(s,'p',**{'class':'trace'});par.text='Anforderungen '
        links(par,[(v,'ShardPacer.html#'+short_anchor(v)) for v in sorted(sources)])
    for el in main.iter():
        if el.tag in ('section','article') and el.get('id'):
            heading=next((c for c in el if re.fullmatch('h[1-6]',c.tag)),None)
            if heading is not None:
                title_id=el.get('id')+'-titel'
                heading.set('id',title_id)
                el.set('aria-labelledby',title_id)
    node(foot,'p','SpecRoad-Planquelle · SHA-256 '+data['source_sha256'],**{'class':'meta'})
    return root


def write_page(root, path):
    path.write_bytes(b'<!doctype html>\n'+ET.tostring(root, encoding='utf-8',method='html')+b'\n')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('dokumentexport',type=Path,help='HTML aus specroad render')
    parser.add_argument('planexport',type=Path,help='JSON aus specroad render --plan')
    parser.add_argument('releaseplan',type=Path,help='JSON des Plans für v1.0.7')
    parser.add_argument('compatibility_plan',type=Path,help='JSON des Plans für v1.2.0')
    parser.add_argument('diagnostics_plan',type=Path,help='JSON des Plans für v1.3.0')
    parser.add_argument('learning_plan',type=Path,help='JSON des Plans für v1.4.0')
    parser.add_argument('environment_plan',type=Path,help='JSON des Plans für v1.5.0')
    parser.add_argument('adapter_plan',type=Path,help='JSON des Plans für v1.6.0')
    args=parser.parse_args()
    project=Path(__file__).resolve().parent
    records, hashes = {}, {}
    for path in (project/'spec').glob('*/*.json'):
        raw = path.read_bytes()
        records[path.stem] = json.loads(raw)
        hashes[path.stem] = sha256(raw).hexdigest()
    evidence_ids = current_review_evidence(project, records)
    reviews = review_index(records, hashes, selected_evidence=evidence_ids or set())
    plans = {
        'ShardPacer-Implementierungsplan-v1.6.0.html': json.loads(args.adapter_plan.read_bytes()),
        'ShardPacer-Implementierungsplan-v1.5.0.html': json.loads(args.environment_plan.read_bytes()),
        'ShardPacer-Implementierungsplan-v1.4.0.html': json.loads(args.learning_plan.read_bytes()),
        'ShardPacer-Implementierungsplan-v1.3.0.html': json.loads(args.diagnostics_plan.read_bytes()),
        'ShardPacer-Implementierungsplan-v1.2.0.html': json.loads(args.compatibility_plan.read_bytes()),
        'ShardPacer-Implementierungsplan-v1.0.7.html': json.loads(args.releaseplan.read_bytes()),
        'ShardPacer-Implementierungsplan.html': json.loads(args.planexport.read_bytes()),
    }
    for data in plans.values():
        if sha256((project/data['source']).read_bytes()).hexdigest()!=data['source_sha256']:
            raise ValueError('Planexport und native Planquelle unterscheiden sich')
    document=document_view(Page(args.dokumentexport.read_text()).root,records,plans,reviews,
                           evidence_ids)
    dest=project/'generated'
    write_page(document,dest/'ShardPacer.html')
    for filename, data in plans.items():
        write_page(plan_view(records,data,reviews,plans),dest/filename)


if __name__=='__main__':
    main()
