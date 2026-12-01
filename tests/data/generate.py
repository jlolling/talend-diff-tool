#!/usr/bin/env python3
"""Erzeugt synthetische Talend-Testjobs für die Integrationstests.

Alle Inhalte sind erfunden: keine echten Namen, Server, SQL-Texte oder Passwörter.
Der Aufbau (Elemente, Attribute, Namespaces, Signatur-Block) folgt echten
Talend-8-Dateien, damit der Parser realistische Eingaben bekommt.

Erzeugt werden zwei Jobs in tests/data/old und tests/data/new:

Demo_Bestellungen_0.1 – tMap mit Variablen; im neuen Stand mit diesen Änderungen:
   1. Rauschen: tDBInput_1 im Canvas verschoben (posX).
   2. SQL (MEMO_SQL QUERY) von tDBInput_1 um eine Zeile erweitert.
   3. tMap_1, Ausgabe out_ok: ORDER_ID und CUSTOMER_ID vertauscht,
      Ausdruck von AMOUNT geändert.
   4. Schema von tDBInput_1: ORDER_ID und CUSTOMER_ID vertauscht,
      Länge von STATUS geändert.
   5. Context „Prod“: neue Variable max_rows, Wert von input_dir geändert,
      internalId von db_host geändert (Rauschen), Passwort geändert (Rauschen).
   6. Job-Einstellung MULTI_THREAD_EXECATION geändert.
   7. Verbindung tDBInput_1 → tJava_1 entfernt, tLogRow_1 → tJava_1 hinzugefügt.
   8. Rauschen: Subjob-Farbe geändert.
   9. Ignorieren: Signatur und Timestamp geändert, routinesParameter geändert.
  10. TABLE-Parameter FIELD_OPTIONS von tDBOutput_1: erste zwei Zeilen vertauscht.
  11. Java-Code von tJava_1 geändert, neue Komponente tJava_2.
  12. Rauschen: modified_date in .properties geändert.
  13. tMap-Variablen: steuer vor netto verschoben, Typ von netto
      id_Double → id_BigDecimal, Ausdruck von brutto geändert, neue Variable rabatt.
  14. Rauschen: Passwort-Parameter von tDBConnection_1 geändert.

Demo_Kette_0.1 – Job unverändert, aber anderer Screenshot und auf der neuen
   Seite keine .properties-Datei.

Aufruf: python3 tests/data/generate.py
"""
import base64
import shutil
import struct
import zlib
from pathlib import Path

HERE = Path(__file__).parent

# ---------------------------------------------------------------------------
# XML-Hilfen
# ---------------------------------------------------------------------------


def esc(value):
    """Escaping wie in Talend-Dateien: Zeilenumbrüche und Tabs als Zeichenreferenzen."""
    return (
        str(value)
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace('"', "&quot;")
        .replace("\r", "&#13;")
        .replace("\n", "&#10;")
        .replace("\t", "&#9;")
    )


def attrs(pairs):
    return "".join(f' {k}="{esc(v)}"' for k, v in pairs)


def param(field, name, value=None, show=None, table=None):
    show_attr = [("show", show)] if show is not None else []
    if table is not None:
        rows = "".join(
            f'\n      <elementValue elementRef="{esc(r)}" value="{esc(v)}"/>' for row in table for r, v in row
        )
        return f"    <elementParameter{attrs([('field', field), ('name', name)] + show_attr)}>{rows}\n    </elementParameter>\n"
    return f"    <elementParameter{attrs([('field', field), ('name', name)] + show_attr + [('value', value)])}/>\n"


def column(name, type_, length="-1", precision="-1", key="false", nullable="true", pattern=""):
    return (
        f'      <column{attrs([("comment", ""), ("key", key), ("length", length), ("name", name), ("nullable", nullable), ("pattern", pattern), ("precision", precision), ("sourceType", ""), ("type", type_), ("usefulColumn", "true")])}>\n'
        f'        <additionalField key="AVRO_TECHNICAL_KEY" value="{esc(name)}"/>\n'
        f"      </column>\n"
    )


def metadata(connector, name, columns, label=None):
    label_attr = [("label", label)] if label else []
    return f"    <metadata{attrs([('connector', connector)] + label_attr + [('name', name)])}>\n{''.join(columns)}    </metadata>\n"


def node(component, pos, unique, params, metadatas="", node_data="", version="0.102"):
    return (
        f'  <node{attrs([("componentName", component), ("componentVersion", version), ("offsetLabelX", "0"), ("offsetLabelY", "0"), ("posX", pos[0]), ("posY", pos[1])])}>\n'
        + param("TEXT", "UNIQUE_NAME", unique, show="false")
        + "".join(params)
        + node_data
        + metadatas
        + "  </node>\n"
    )


def connection(connector, label, source, target, metaname, unique, line_style="0"):
    return (
        f'  <connection{attrs([("connectorName", connector), ("label", label), ("lineStyle", line_style), ("metaname", metaname), ("offsetLabelX", "0"), ("offsetLabelY", "0"), ("source", source), ("target", target)])}>\n'
        f"  " + param("TEXT", "UNIQUE_NAME", unique, show="false") + "  </connection>\n"
    )


def subjob(start, color):
    return (
        "  <subjob>\n"
        + param("TEXT", "UNIQUE_NAME", start, show="false")
        + param("COLOR", "SUBJOB_TITLE_COLOR", "92;131;150", show="false")
        + param("COLOR", "SUBJOB_COLOR", color)
        + "  </subjob>\n"
    )


def entry(name, type_, expression=None, nullable=False):
    a = []
    if expression is not None:
        a.append(("expression", expression))
    a.append(("name", name))
    if nullable:
        a.append(("nullable", "true"))
    a.append(("type", type_))
    return f"        <mapperTableEntries{attrs(a)}/>\n"


def signature(digest, stamp):
    return (
        '  <Signature xmlns="http://www.w3.org/2000/09/xmldsig#" Id="sig-demo">'
        '<SignedInfo><CanonicalizationMethod Algorithm="http://www.w3.org/TR/2001/REC-xml-c14n-20010315"/>'
        '<SignatureMethod Algorithm="http://www.w3.org/2001/04/xmldsig-more#rsa-sha256"/>'
        '<Reference URI=""><Transforms><Transform Algorithm="http://www.w3.org/2000/09/xmldsig#enveloped-signature"/></Transforms>'
        f'<DigestMethod Algorithm="http://www.w3.org/2001/04/xmlenc#sha256"/><DigestValue>{digest}</DigestValue></Reference></SignedInfo>'
        f"<SignatureValue>{digest}{digest}</SignatureValue>"
        "<KeyInfo><X509Data><X509SubjectName>CN=Demo</X509SubjectName><X509Certificate>RGVtbw==</X509Certificate></X509Data></KeyInfo>"
        '<Object><SignatureProperties><SignatureProperty Id="ts-demo" Target="#sig-demo">'
        f"<Timestamp>{stamp}</Timestamp></SignatureProperty></SignatureProperties></Object></Signature>\n"
    )


def process(default_context, contexts, params, nodes, connections, subjobs, sig):
    return (
        '<?xml version="1.0" encoding="UTF-8" standalone="no"?>'
        '<talendfile:ProcessType xmlns:talendfile="platform:/resource/org.talend.model/model/TalendFile.xsd" '
        'xmlns:TalendMapper="http://www.talend.org/mapper" xmlns:xmi="http://www.omg.org/XMI" '
        f'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" defaultContext="{default_context}" jobType="Standard" xmi:version="2.0">\n'
        + contexts
        + "  <parameters>\n"
        + "".join(params)
        + "  </parameters>\n"
        + "".join(nodes)
        + "".join(connections)
        + "".join(subjobs)
        + sig
        + "</talendfile:ProcessType>\n"
    )


def context(name, variables):
    body = "".join(f"    <contextParameter{attrs(v)}/>\n" for v in variables)
    return f'  <context confirmationNeeded="false" hide="false" name="{name}">\n{body}  </context>\n'


def ctx_var(name, type_, value, internal_id, comment=""):
    return [
        ("comment", comment),
        ("internalId", internal_id),
        ("name", name),
        ("prompt", f"{name}?"),
        ("promptNeeded", "false"),
        ("repositoryContextId", "built-in"),
        ("type", type_),
        ("value", value),
    ]


def properties(label, modified):
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<xmi:XMI xmi:version="2.0" xmlns:xmi="http://www.omg.org/XMI" xmlns:TalendProperties="http://www.talend.org/properties">\n'
        f'  <TalendProperties:Property xmi:id="_p1" id="_id1" label="{label}" version="0.1" statusCode="" item="_i1" displayName="{label}" purpose="Demo" description="Synthetischer Testjob">\n'
        '    <author href="../talend.project#_a1"/>\n'
        '    <additionalProperties xmi:id="_ap1" key="created_product_version" value="8.0.1"/>\n'
        '    <additionalProperties xmi:id="_ap2" key="created_date" value="2026-01-05T09:00:00.000+0100"/>\n'
        f'    <additionalProperties xmi:id="_ap3" key="modified_date" value="{modified}"/>\n'
        "  </TalendProperties:Property>\n"
        '  <TalendProperties:ItemState xmi:id="_s1" path=""/>\n'
        f'  <TalendProperties:ProcessItem xmi:id="_i1" property="_p1" state="_s1"><process href="{label}_0.1.item#/"/></TalendProperties:ProcessItem>\n'
        "</xmi:XMI>\n"
    )


# ---------------------------------------------------------------------------
# Screenshot: kleines PNG mit Kästchen für die Komponenten
# ---------------------------------------------------------------------------


def png(width, height, boxes):
    pixels = [[(250, 250, 250)] * width for _ in range(height)]
    for x0, y0, w, h, color in boxes:
        for y in range(y0, min(y0 + h, height)):
            for x in range(x0, min(x0 + w, width)):
                pixels[y][x] = color
    raw = b"".join(b"\x00" + bytes(c for px in row for c in px) for row in pixels)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def screenshot(boxes):
    data = base64.b64encode(png(240, 120, boxes)).decode()
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<talendfile:ScreenshotsMap xmi:version="2.0" xmlns:xmi="http://www.omg.org/XMI" '
        f'xmlns:talendfile="platform:/resource/org.talend.model/model/TalendFile.xsd" key="process" value="{data}"/>\n'
    )


BLUE, GREEN, ORANGE = (70, 120, 200), (60, 160, 90), (220, 140, 40)

# ---------------------------------------------------------------------------
# Job „Demo_Bestellungen“
# ---------------------------------------------------------------------------


def bestellungen(new):
    pw = "enc:system.encryption.key.v1:ZGVtby1uZXU=" if new else "enc:system.encryption.key.v1:ZGVtby1hbHQ="
    prod_vars = [
        ctx_var("db_host", "id_String", "db.example.invalid", "_ctx_host_2" if new else "_ctx_host_1"),
        ctx_var("db_password", "id_Password", pw, "_ctx_pw"),
        ctx_var("input_dir", "id_Directory", "/data/demo/eingang_neu" if new else "/data/demo/eingang", "_ctx_dir"),
    ]
    if new:
        prod_vars.append(ctx_var("max_rows", "id_Integer", "1000", "_ctx_max", comment="neu"))
    contexts = context(
        "Default",
        [
            ctx_var("db_host", "id_String", "localhost", "_ctx_host_d"),
            ctx_var("db_password", "id_Password", "enc:system.encryption.key.v1:ZGVmYXVsdA==", "_ctx_pw_d"),
            ctx_var("input_dir", "id_Directory", "/tmp/demo", "_ctx_dir_d"),
        ],
    ) + context("Prod", prod_vars)

    job_params = [
        param("CLOSED_LIST", "LOG4J_RUN_LEVEL", "Info", show="false"),
        param("TEXT", "SCREEN_OFFSET_X", "0", show="false"),
        param("TEXT", "SCREEN_OFFSET_Y", "0", show="false"),
        param("CHECK", "MULTI_THREAD_EXECATION", "true" if new else "false"),
        param("TEXT", "PARALLELIZE_UNIT_SIZE", "25000"),
        param("CHECK", "IMPLICIT_TCONTEXTLOAD", "false"),
        '    <routinesParameter id="_r1" name="Mathematical"/>\n',
        '    <routinesParameter id="_r2" name="StringHandling"/>\n',
    ]
    if new:
        job_params.append('    <routinesParameter id="_r3" name="TalendDate"/>\n')

    order_cols = [
        column("ORDER_ID", "id_Integer", "10", "0", key="true", nullable="false"),
        column("CUSTOMER_ID", "id_Integer", "10", "0", nullable="false"),
        column("AMOUNT", "id_BigDecimal", "12", "2"),
        column("QUANTITY", "id_Integer", "6", "0"),
        column("ORDER_DATE", "id_Date", pattern='"yyyy-MM-dd"'),
        column("STATUS", "id_String", "30" if new else "20"),
    ]
    if new:
        order_cols[0], order_cols[1] = order_cols[1], order_cols[0]

    sql_lines = [
        '"SELECT',
        "  o.ORDER_ID",
        ", o.CUSTOMER_ID",
        ", o.AMOUNT",
        ", o.QUANTITY",
        ", o.ORDER_DATE",
        ", o.STATUS",
        "FROM DEMO.ORDERS o",
        "WHERE o.ORDER_DATE >= CURRENT_DATE - 30",
        'ORDER BY o.ORDER_ID"',
    ]
    if new:
        sql_lines.insert(8, "  AND o.STATUS <> 'CANCELLED'")
    sql = "\r\n".join(sql_lines)

    nodes = [
        node(
            "tMysqlConnection",
            ("64", "64"),
            "tDBConnection_1",
            [
                param("TEXT", "HOST", "context.db_host"),
                param("TEXT", "PORT", '"3306"'),
                param("TEXT", "USER", '"demo"'),
                param("PASSWORD", "PASS", pw),
            ],
            metadatas=metadata("FLOW", "tDBConnection_1", []),
        ),
        node(
            "tMysqlInput",
            ("224" if new else "192", "192"),
            "tDBInput_1",
            [
                param("CHECK", "USE_EXISTING_CONNECTION", "true"),
                param("COMPONENT_LIST", "CONNECTION", "tDBConnection_1"),
                param("DBTABLE", "TABLE", '"ORDERS"'),
                param("MEMO_SQL", "QUERY", sql),
            ],
            metadatas=metadata("FLOW", "tDBInput_1", order_cols),
        ),
        node(
            "tMap",
            ("384", "192"),
            "tMap_1",
            [param("EXTERNAL", "MAP", ""), param("CLOSED_LIST", "LINK_STYLE", "AUTO")],
            node_data=tmap_data(new),
            metadatas=metadata(
                "FLOW",
                "out_ok",
                [
                    column("ORDER_ID", "id_Integer", "10", "0", key="true", nullable="false"),
                    column("CUSTOMER_ID", "id_Integer", "10", "0", nullable="false"),
                    column("AMOUNT", "id_BigDecimal", "12", "2"),
                    column("BRUTTO", "id_BigDecimal", "12", "2"),
                ],
                label="out_ok",
            )
            + metadata(
                "FLOW",
                "out_reject",
                [column("ORDER_ID", "id_Integer", "10", "0", nullable="false"), column("REASON", "id_String", "100")],
                label="out_reject",
            ),
            version="2.1",
        ),
        node(
            "tMysqlOutput",
            ("576", "160"),
            "tDBOutput_1",
            [
                param("COMPONENT_LIST", "CONNECTION", "tDBConnection_1"),
                param("DBTABLE", "TABLE", '"ORDERS_CLEAN"'),
                param("CLOSED_LIST", "DATA_ACTION", "INSERT_OR_UPDATE"),
                param(
                    "TABLE",
                    "FIELD_OPTIONS",
                    show="false",
                    table=field_options(new),
                ),
            ],
            metadatas=metadata(
                "FLOW",
                "tDBOutput_1",
                [
                    column("ORDER_ID", "id_Integer", "10", "0", key="true", nullable="false"),
                    column("CUSTOMER_ID", "id_Integer", "10", "0", nullable="false"),
                    column("AMOUNT", "id_BigDecimal", "12", "2"),
                    column("BRUTTO", "id_BigDecimal", "12", "2"),
                ],
            )
            + metadata("REJECT", "REJECT", [column("errorCode", "id_String", "255"), column("errorMessage", "id_String", "255")]),
        ),
        node(
            "tLogRow",
            ("576", "256"),
            "tLogRow_1",
            [param("CHECK", "BASIC_MODE", "true"), param("TEXT", "FIELDSEPARATOR", '"|"')],
            metadatas=metadata("FLOW", "tLogRow_1", []),
        ),
        node(
            "tJava",
            ("192", "352"),
            "tJava_1",
            [
                param(
                    "MEMO_JAVA",
                    "CODE",
                    "// Abschluss\nSystem.out.println(\"Bestellungen verarbeitet: \" + globalMap.get(\"tDBInput_1_NB_LINE\"));"
                    + ("\nSystem.out.println(\"Ende: \" + TalendDate.getDate(\"yyyy-MM-dd HH:mm\"));" if new else ""),
                ),
                param("MEMO_IMPORT", "IMPORT", "//import java.util.List;"),
            ],
            metadatas=metadata("FLOW", "tJava_1", []),
            version="0.101",
        ),
    ]
    if new:
        nodes.append(
            node(
                "tJava",
                ("384", "352"),
                "tJava_2",
                [param("MEMO_JAVA", "CODE", 'System.out.println("fertig");')],
                metadatas=metadata("FLOW", "tJava_2", []),
                version="0.101",
            )
        )

    connections = [
        connection("SUBJOB_OK", "OnSubjobOk", "tDBConnection_1", "tDBInput_1", "tDBConnection_1", "OnSubjobOk1", "1"),
        connection("FLOW", "row1", "tDBInput_1", "tMap_1", "tDBInput_1", "row1"),
        connection("FLOW", "out_ok", "tMap_1", "tDBOutput_1", "out_ok", "out_ok"),
        connection("FLOW", "out_reject", "tMap_1", "tLogRow_1", "out_reject", "out_reject"),
    ]
    if new:
        connections.append(connection("SUBJOB_OK", "OnSubjobOk", "tLogRow_1", "tJava_1", "tLogRow_1", "OnSubjobOk2", "1"))
    else:
        connections.append(connection("SUBJOB_OK", "OnSubjobOk", "tDBInput_1", "tJava_1", "tDBInput_1", "OnSubjobOk2", "1"))

    subjobs = [
        subjob("tDBConnection_1", "220;230;240" if new else "207;226;236"),
        subjob("tDBInput_1", "207;226;236"),
        subjob("tJava_1", "207;226;236"),
    ]
    sig = signature("bmV1" if new else "YWx0", "2026-03-02T10:00:00Z" if new else "2026-02-01T10:00:00Z")
    return process("Prod", contexts, job_params, nodes, connections, subjobs, sig)


def field_options(new):
    rows = [
        [("SCHEMA_COLUMN", "ORDER_ID"), ("UPDATE_KEY", "true"), ("DELETE_KEY", "false"), ("UPDATABLE", "false")],
        [("SCHEMA_COLUMN", "CUSTOMER_ID"), ("UPDATE_KEY", "false"), ("DELETE_KEY", "false"), ("UPDATABLE", "true")],
        [("SCHEMA_COLUMN", "AMOUNT"), ("UPDATE_KEY", "false"), ("DELETE_KEY", "false"), ("UPDATABLE", "true")],
        [("SCHEMA_COLUMN", "BRUTTO"), ("UPDATE_KEY", "false"), ("DELETE_KEY", "false"), ("UPDATABLE", "true")],
    ]
    if new:
        rows[0], rows[1] = rows[1], rows[0]
    return rows


def tmap_data(new):
    inputs = (
        '      <inputTables lookupMode="LOAD_ONCE" matchingMode="UNIQUE_MATCH" name="row1" sizeState="INTERMEDIATE">\n'
        + entry("ORDER_ID", "id_Integer")
        + entry("CUSTOMER_ID", "id_Integer")
        + entry("AMOUNT", "id_BigDecimal", nullable=True)
        + entry("QUANTITY", "id_Integer", nullable=True)
        + entry("ORDER_DATE", "id_Date", nullable=True)
        + entry("STATUS", "id_String", nullable=True)
        + "      </inputTables>\n"
    )
    if new:
        variables = [
            entry("steuer", "id_BigDecimal", "row1.AMOUNT.multiply(new BigDecimal(\"0.19\"))", nullable=True),
            entry("netto", "id_BigDecimal", "row1.AMOUNT", nullable=True),
            entry("rabatt", "id_BigDecimal", "row1.QUANTITY > 100 ? new BigDecimal(\"0.05\") : BigDecimal.ZERO", nullable=True),
            entry("brutto", "id_BigDecimal", "Var.netto.add(Var.steuer)\n    .subtract(Var.netto.multiply(Var.rabatt))", nullable=True),
            entry("menge_ok", "id_Boolean", "row1.QUANTITY != null && row1.QUANTITY > 0"),
        ]
    else:
        variables = [
            entry("netto", "id_Double", "row1.AMOUNT.doubleValue()", nullable=True),
            entry("steuer", "id_BigDecimal", "row1.AMOUNT.multiply(new BigDecimal(\"0.19\"))", nullable=True),
            entry("brutto", "id_BigDecimal", "row1.AMOUNT.add(Var.steuer)", nullable=True),
            entry("menge_ok", "id_Boolean", "row1.QUANTITY != null && row1.QUANTITY > 0"),
        ]
    var_table = '      <varTables minimized="false" name="Var" sizeState="INTERMEDIATE">\n' + "".join(variables) + "      </varTables>\n"
    ok_entries = [
        entry("ORDER_ID", "id_Integer", "row1.ORDER_ID"),
        entry("CUSTOMER_ID", "id_Integer", "row1.CUSTOMER_ID"),
        entry("AMOUNT", "id_BigDecimal", "Var.netto" if new else "row1.AMOUNT", nullable=True),
        entry("BRUTTO", "id_BigDecimal", "Var.brutto", nullable=True),
    ]
    if new:
        ok_entries[0], ok_entries[1] = ok_entries[1], ok_entries[0]
    out_ok = (
        '      <outputTables activateExpressionFilter="true" expressionFilter="Var.menge_ok" name="out_ok" sizeState="INTERMEDIATE">\n'
        + "".join(ok_entries)
        + "      </outputTables>\n"
    )
    out_reject = (
        '      <outputTables name="out_reject" reject="true" sizeState="INTERMEDIATE">\n'
        + entry("ORDER_ID", "id_Integer", "row1.ORDER_ID")
        + entry("REASON", "id_String", '"Menge ungültig"', nullable=True)
        + "      </outputTables>\n"
    )
    return '    <nodeData xsi:type="TalendMapper:MapperData">\n      <uiProperties/>\n' + var_table + out_ok + out_reject + inputs + "    </nodeData>\n"


# ---------------------------------------------------------------------------
# Job „Demo_Kette“
# ---------------------------------------------------------------------------


def kette():
    nodes = [
        node("tJava", ("64", "64"), "tJava_1", [param("MEMO_JAVA", "CODE", 'System.out.println("Start");')], metadatas=metadata("FLOW", "tJava_1", []), version="0.101"),
        node("tRunJob", ("224", "64"), "tRunJob_1", [param("PROCESS_TYPE", "PROCESS", "Demo_Bestellungen")], metadatas=metadata("FLOW", "tRunJob_1", [])),
    ]
    connections = [connection("SUBJOB_OK", "OnSubjobOk", "tJava_1", "tRunJob_1", "tJava_1", "OnSubjobOk1", "1")]
    return process(
        "Default",
        context("Default", [ctx_var("run_date", "id_Date", "2026-01-01", "_ctx_rd")]),
        [param("CHECK", "MULTI_THREAD_EXECATION", "false")],
        nodes,
        connections,
        [subjob("tJava_1", "207;226;236")],
        signature("a2V0dGU=", "2026-02-01T10:00:00Z"),
    )


def write(path, text):
    path.write_bytes(text.encode("utf-8"))


def main():
    for side in ("old", "new"):
        d = HERE / side
        if d.exists():
            shutil.rmtree(d)
        d.mkdir()
        new = side == "new"

        write(d / "Demo_Bestellungen_0.1.item", bestellungen(new))
        write(
            d / "Demo_Bestellungen_0.1.properties",
            properties("Demo_Bestellungen", "2026-03-02T10:00:00.000+0100" if new else "2026-02-01T10:00:00.000+0100"),
        )
        # Gleicher Screenshot auf beiden Seiten: Verschieben ändert ihn in Talend zwar,
        # hier soll der Jobdesign-Knoten aber unverändert bleiben.
        write(
            d / "Demo_Bestellungen_0.1.screenshot",
            screenshot([(10, 40, 30, 20, BLUE), (60, 40, 30, 20, BLUE), (110, 40, 30, 20, ORANGE), (170, 30, 30, 20, GREEN), (170, 70, 30, 20, GREEN)]),
        )

        write(d / "Demo_Kette_0.1.item", kette())
        if not new:
            write(d / "Demo_Kette_0.1.properties", properties("Demo_Kette", "2026-02-01T10:00:00.000+0100"))
        boxes = [(20, 50, 40, 20, BLUE), (100, 50, 40, 20, GREEN)]
        if new:
            boxes.append((180, 50, 40, 20, ORANGE))
        write(d / "Demo_Kette_0.1.screenshot", screenshot(boxes))
    print("erzeugt:", sorted(p.relative_to(HERE).as_posix() for p in HERE.glob("*/*")))


if __name__ == "__main__":
    main()
