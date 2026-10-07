import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest
from unittest.mock import patch
from http.server import BaseHTTPRequestHandler, HTTPServer
from hub.adapters.chat import request_model, collect_files

class AdapterTests(unittest.TestCase):
    def test_context_scope_and_actual_http_protocol(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);(root/'src').mkdir();(root/'private').mkdir()
            (root/'src/code.py').write_text('value=1');(root/'private/secret.txt').write_text('not-in-scope')
            subprocess.run(['git','init'],cwd=root,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,check=True)
            subprocess.run(['git','add','.'],cwd=root,check=True)
            seen={}
            class Handler(BaseHTTPRequestHandler):
                def do_POST(self):
                    seen['body']=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
                    response=json.dumps({'choices':[{'message':{'content':json.dumps({'summary':'Fixture output','changes':[],'evidence_refs':['fixture:model']})}}],'usage':{'total_tokens':10}}).encode()
                    self.send_response(200);self.send_header('Content-Length',str(len(response)));self.end_headers();self.wfile.write(response)
                def log_message(self,*args):pass
            server=HTTPServer(('127.0.0.1',0),Handler);thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
            payload={'workspace':tmp,'allowed_paths':['src'],'data_egress_approved':True,'context':{'rule':'approved'}}
            try:
                with patch.dict(os.environ,{'MODEL_ENDPOINT':'http://127.0.0.1:'+str(server.server_port),
                    'MODEL_NAME':'fixture-model','MODEL_API_KEY':'fixture-key'}):answer=request_model(payload)
                self.assertEqual(answer['summary'],'Fixture output');self.assertEqual(answer['model_metadata']['usage']['total_tokens'],10)
                prompt=seen['body']['messages'][1]['content'];self.assertIn('src/code.py',prompt);self.assertNotIn('not-in-scope',prompt)
                with self.assertRaises(ValueError):request_model({**payload,'data_egress_approved':False})
                self.assertEqual(len(collect_files(payload)['files']),1)
            finally:server.shutdown();server.server_close();thread.join()

if __name__=='__main__':unittest.main()
