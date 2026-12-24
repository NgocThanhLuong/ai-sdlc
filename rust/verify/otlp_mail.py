# Real clients against `aisdlc trace` and `aisdlc mail`: the official OpenTelemetry exporter and smtplib.
import os, smtplib, subprocess, sys, time
from email.message import EmailMessage

os.makedirs('/tmp/p', exist_ok=True)
os.chdir('/tmp/p')
exe = '/tmp/target/debug/aisdlc'
servers = [subprocess.Popen([exe, 'trace', 'run', '--port', '4318']), subprocess.Popen([exe, 'mail', 'run', '--port', '2525'])]
time.sleep(1)

def out(*args):
    done = subprocess.run([exe] + list(args), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=60)
    text = done.stdout.decode('utf-8')
    assert done.returncode == 0, (args, text)
    return text

try:
    from opentelemetry.sdk.resources import Resource
    from opentelemetry.sdk.trace import TracerProvider
    from opentelemetry.sdk.trace.export import BatchSpanProcessor
    from opentelemetry.exporter.otlp.proto.http.trace_exporter import OTLPSpanExporter
    provider = TracerProvider(resource=Resource.create({'service.name': 'shop'}))
    provider.add_span_processor(BatchSpanProcessor(OTLPSpanExporter(endpoint='http://127.0.0.1:4318/v1/traces')))
    tracer = provider.get_tracer('verify')
    with tracer.start_as_current_span('GET /orders') as root:
        trace_id = format(root.get_span_context().trace_id, '032x')
        try:
            with tracer.start_as_current_span('SELECT orders'):
                raise ValueError('boom')
        except ValueError:
            pass
    provider.force_flush()
    provider.shutdown()
    listed, shown = out('trace', 'list'), out('trace', 'show', trace_id)
    print(listed, shown)
    assert trace_id in listed and 'GET /orders' in shown and 'SELECT orders' in shown and 'shop' in shown and 'boom' in shown

    mail = EmailMessage()
    mail['From'], mail['To'], mail['Subject'] = 'app@shop.test', 'ops@shop.test', 'Đơn hàng lỗi'
    mail.set_content('Đơn 42 không thanh toán được.\n.\nHết.')
    mail.add_attachment(b'a,b\n1,2\n', maintype='text', subtype='csv', filename='don.csv')
    with smtplib.SMTP('127.0.0.1', 2525, timeout=10) as smtp:
        smtp.send_message(mail)
    listed = out('mail', 'wait', '--any', '--to', 'ops@shop.test', '--subject', 'Đơn hàng', '--timeout', '10')
    print(listed)

    print(out('mail', 'list'))
    print('OK')
finally:
    for server in servers:
        server.kill()
