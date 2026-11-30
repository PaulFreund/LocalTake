// Private synthetic copies only. Actual native/Web producers are supplied by
// native-original-import-smoke; all processes remain owned by that driver.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdir,readFile,writeFile,stat} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {allWebFiles} from './native-web-catalog-cases.mjs';
const hash=b=>createHash('sha256').update(b).digest('hex');
const pins=files=>files.map(([path,data,mtimeMs])=>({path,bytes:Buffer.from(data,'base64').length,sha256:hash(Buffer.from(data,'base64')),mtimeMs}));

export async function partialImportCases({root,label,directory,recording:r,cli,Probe,browser,materialize,samples,partialUiEnabled=false}){
 const original=await allWebFiles(directory),source=join(root,label+'-partial-source'),destination=join(root,label+'-partial-target');
 await materialize(source,original);await mkdir(destination);
 const base=join('local',r.recordingId,r.participantId),media=original.find(([p])=>p.endsWith('.wav'))[0];
 const tail=join(source,media.replace(/[^/]+$/,'unconfirmed-tail.wav'));await writeFile(tail,'unconfirmed synthetic evidence');
 const sourceBefore=await allWebFiles(source),args=[source,destination,r.recordingId,r.participantId];
 const imported=await cli('partial_originals_import',args);assert.equal(imported.sourceComplete,false);assert.equal(imported.destinationComplete,false);assert(imported.originalFileHashesVerified);assert.equal(imported.completionCopied,false);assert.equal(imported.uncommittedCopied,false);assert.equal(imported.networkDeliveryVerified,false);assert.equal(imported.retirementAllowed,false);
 assert.equal(imported.mediaFiles,3);assert.equal(imported.originalFiles,13);assert.equal(imported.copiedFiles,13);assert.equal(imported.reusedFiles,0);assert.equal(imported.sourceUncommitted.length,1);
 const stored=JSON.parse(await readFile(imported.receipt,'utf8'));assert.equal(stored.scope,'participant-originals-partial');assert.equal(stored.confirmedSegments,3);assert.equal(stored.destinationFingerprint,imported.destinationFingerprint);assert.equal(hash(await readFile(imported.receipt)),imported.receiptSha256);
 assert(!await stat(join(destination,base,'completion.json')).then(()=>true,()=>false));
 const after=await allWebFiles(destination);assert.equal(after.length,14);
 const repeated=await cli('partial_originals_import',args);assert.equal(repeated.copiedFiles,0);assert.equal(repeated.reusedFiles,13);assert.equal(repeated.receiptSha256,imported.receiptSha256);assert.deepEqual(await allWebFiles(destination),after);assert.deepEqual(await allWebFiles(source),sourceBefore);
 const reopened=new Probe(destination);await reopened.wait('ready');const report=(await reopened.request({type:'report',recordingId:r.recordingId,participantId:r.participantId},'report')).report;assert(!report.complete&&!report.coverageVerified);assert.equal(report.segments.length,3);await reopened.close();
 const webReopened=await browser.act(`
  const root=await(await navigator.storage.getDirectory()).getDirectoryHandle('partial-reopen-'+crypto.randomUUID(),{create:true});
  for(const[p,b]of ${JSON.stringify(after.map(([p,b])=>[p,b]))}){const parts=p.split('/');let parent=root;for(const s of parts.slice(0,-1))parent=await parent.getDirectoryHandle(s,{create:true});const w=await(await parent.getFileHandle(parts.at(-1),{create:true})).createWritable();await w.write(Uint8Array.from(atob(b),c=>c.charCodeAt(0)));await w.close();}
  const{LocalStore}=await import('/src/storage/store.ts'),s=await new LocalStore(root).scan(${JSON.stringify(r.recordingId)},${JSON.stringify(r.participantId)});return{complete:s.complete,segments:s.segments.length};
 `);assert.equal(webReopened.complete,false);assert.equal(webReopened.segments,3);
 const exports=join(root,label+'-partial-exports');await mkdir(exports);
 const audio=await cli('audio_export',[destination,exports,r.recordingId,r.participantId]);assert.equal(audio.timeline.sourceComplete,false);const wav=await readFile(join(audio.directory,audio.timeline.outputs[0].file));assert.deepEqual(wav.subarray(56),samples);
 const video=await cli('video_export',[destination,exports,r.recordingId,r.participantId]);assert.equal(video.timeline.sourceComplete,false);const mp4=await readFile(join(video.directory,video.timeline.outputs[0].file));
 const decodedVideoFrames=await browser.act(`const m=await import('/@fs/'+${JSON.stringify(resolve('node_modules/mediabunny/dist/bundles/mediabunny.mjs').replaceAll('\\','/'))});const bytes=Uint8Array.from(atob(${JSON.stringify(mp4.toString('base64'))}),c=>c.charCodeAt(0));const input=new m.Input({source:new m.BufferSource(bytes),formats:m.ALL_FORMATS});try{let n=0;for await(const f of new m.VideoSampleSink(await input.getPrimaryVideoTrack()).samples()){n++;f.close();}return n;}finally{input.dispose();}`);assert.equal(decodedVideoFrames,30);
 const strictTarget=join(root,label+'-partial-strict-target');await mkdir(strictTarget);await cli('originals_import',[source,strictTarget,r.recordingId,r.participantId],false);assert.deepEqual(await allWebFiles(strictTarget),[]);
 const fullRejected=join(root,label+'-full-refused-as-partial');await mkdir(fullRejected);await cli('partial_originals_import',[directory,fullRejected,r.recordingId,r.participantId],false);assert.deepEqual(await allWebFiles(fullRejected),[]);
 const completedTargetBefore=await allWebFiles(join(root,label+'-imported'));await cli('partial_originals_import',[source,join(root,label+'-imported'),r.recordingId,r.participantId],false);assert.deepEqual(await allWebFiles(join(root,label+'-imported')),completedTargetBefore);
 const upgraded=join(root,label+'-upgraded-partial-target');await materialize(upgraded,after);const upgradeBefore=await allWebFiles(upgraded);
 const upgrade=await cli('originals_import',[directory,upgraded,r.recordingId,r.participantId]);assert(upgrade.sourceComplete&&upgrade.destinationComplete);assert.equal(upgrade.copiedFiles,1);assert.equal(upgrade.reusedFiles,13);const upgradeAfter=await allWebFiles(upgraded);for(const old of upgradeBefore)assert(upgradeAfter.some(now=>JSON.stringify(now)===JSON.stringify(old)));
 const upgradeProbe=new Probe(upgraded);await upgradeProbe.wait('ready');assert((await upgradeProbe.request({type:'report',recordingId:r.recordingId,participantId:r.participantId},'report')).report.complete);await upgradeProbe.close();
 const corruptSource=join(root,label+'-corrupt-partial-source'),corruptTarget=join(root,label+'-corrupt-partial-target');await materialize(corruptSource,original);await mkdir(corruptTarget);const corrupted=Buffer.from(original.find(([p])=>p===media)[1],'base64');corrupted[corrupted.length-1]^=1;await writeFile(join(corruptSource,media),corrupted);const corruptBefore=await allWebFiles(corruptSource);
 const corruptImport=await cli('partial_originals_import',[corruptSource,corruptTarget,r.recordingId,r.participantId]);assert.equal(corruptImport.mediaFiles,2);assert.equal(corruptImport.destinationComplete,false);assert.equal(corruptImport.sourceUncommitted.length,1);assert(!await stat(join(corruptTarget,media)).then(()=>true,()=>false));assert.deepEqual(await allWebFiles(corruptSource),corruptBefore);
 assert.deepEqual(await allWebFiles(source),sourceBefore);assert.deepEqual(await allWebFiles(destination),after);assert.deepEqual(await allWebFiles(directory),original);
 const ui=partialUiEnabled?await cli('original_import_ui_smoke',[root,source,'--partial',directory]):undefined;
 if(partialUiEnabled)for(const key of ['passed','partialMode','fullIdentityAndScopeRendered','repeatPreservedBytesAndMtime','sourceBytesAndMtimePreserved','targetConflictPreserved','previousResultCleared','recoveredAfterConflict','rejectedAlternativePreserved','fullRejectedAndPreserved','synchronousUiBusyGuards','defaultSelectionBlank','sourceChangeClearedSelection','actualActorJoined','allArchiveAndProfileOwnersReleased'])assert.equal(ui[key],true,key);
 assert.deepEqual(await allWebFiles(source),sourceBefore);assert.deepEqual(await allWebFiles(destination),after);
 return{case:'partial-'+label,source,destination,recording:r,imported,repeated,receipt:stored,sourceFiles:pins(sourceBefore),files:pins(after),nativeReopenedPartial:true,webReopened,pcmSampleFrames:48000,decodedVideoFrames,ui,
  strictImportRejected:true,completeSourceRejected:true,existingCompletedTargetPreserved:true,sourceUnchanged:true,repeatPreservesBytesAndMtime:true,
  upgrade:{destination:upgraded,result:upgrade,files:pins(upgradeAfter),previousPartialReceiptPreserved:true},
  corrupt:{source:corruptSource,destination:corruptTarget,result:corruptImport,sourceFiles:pins(corruptBefore),files:pins(await allWebFiles(corruptTarget)),sourceUnchanged:true,unconfirmedMediaNotCopied:true}};
}
