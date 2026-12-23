# Runs inside ArcGIS Pro's Python window: exec(open(r'C:\inapp.py').read())
# Exercises maps, scenes, layouts, tools, exports and saving; writes C:\inapp.txt
import arcpy, os, time, traceback
LOG=r'C:\inapp.txt'; OUT=r'C:\inapp_out'; os.makedirs(OUT,exist_ok=True); open(LOG,'w').close()
def say(s): open(LOG,'a').write(s+'\n')
def step(name,f):
    t=time.time()
    try: r=f(); say(f'ok    {time.time()-t:6.1f}s {name} {r if r is not None else ""}')
    except BaseException as e: say(f'FAIL  {time.time()-t:6.1f}s {name}: {type(e).__name__} {str(e)[:300]!r}'); r=None
    return r
arcpy.env.overwriteOutput=True
P=arcpy.mp.ArcGISProject('CURRENT'); GDB=os.path.join(OUT,'t.gdb'); st={}
step('create geodatabase',lambda:None if arcpy.Exists(GDB) else str(arcpy.management.CreateFileGDB(OUT,'t.gdb')))
sr=arcpy.SpatialReference(26912)
step('random points',lambda:str(arcpy.management.CreateRandomPoints(GDB,'pts',None,arcpy.Extent(430000,4440000,450000,4460000),800)))
step('define projection',lambda:arcpy.management.DefineProjection(GDB+r'\pts',sr) and None)
step('buffer',lambda:arcpy.analysis.Buffer(GDB+r'\pts',GDB+r'\buf','200 Meters',dissolve_option='ALL') and None)
step('add field, calculate',lambda:arcpy.management.CalculateField(GDB+r'\pts','v','!OBJECTID! % 7','PYTHON3',field_type='LONG') and None)
step('point to raster',lambda:arcpy.conversion.PointToRaster(GDB+r'\pts','v',GDB+r'\ras',cellsize=100) and None)
step('raster math',lambda:(arcpy.Raster(GDB+r'\ras')*2).save(GDB+r'\ras2'))
for ext,f in (('shp',lambda:arcpy.conversion.ExportFeatures(GDB+r'\pts',OUT+r'\pts.shp')),('geojson',lambda:arcpy.conversion.FeaturesToJSON(GDB+r'\pts',OUT+r'\pts.geojson',geoJSON='GEOJSON')),
    ('xlsx',lambda:arcpy.conversion.TableToExcel(GDB+r'\pts',OUT+r'\pts.xlsx')),('csv',lambda:arcpy.conversion.ExportTable(GDB+r'\pts',OUT+r'\pts.csv')),('gpkg',lambda:(arcpy.management.CreateSQLiteDatabase(OUT+r'\t.gpkg','GEOPACKAGE'),arcpy.conversion.ExportFeatures(GDB+r'\pts',OUT+r'\t.gpkg\pts')))):
    step('export '+ext,lambda:f() and None)
def view(kind,name):
    m=P.createMap(name,kind); m.addDataFromPath(GDB+r'\pts'); m.addDataFromPath(GDB+r'\buf'); m.openView(); st[name]=m; return m.mapType
for kind,name in (('MAP','T2D'),('SCENE','TLocal'),('GLOBE','TGlobe')): step('new '+name,lambda:view(kind,name)); time.sleep(6)
def layout():
    l=P.createLayout(11,8.5,'INCH','TLayout'); mf=l.createMapFrame(arcpy.Polygon(arcpy.Array([arcpy.Point(*q) for q in((.5,.5),(.5,8),(10.5,8),(10.5,.5))])),st.get('T2D') or P.listMaps()[0],'mf'); l.openView(); st['L']=l
step('new layout',layout); time.sleep(3)
for ext in ('PDF','PNG','JPEG','SVG','TIFF','EPS','EMF'):
    f=OUT+r'\layout.'+{'JPEG':'jpg','TIFF':'tif'}.get(ext,ext.lower())
    step('layout to '+ext,lambda:getattr(st['L'],'exportTo'+ext)(f) and f'{os.path.getsize(f)} bytes')
step('save project',lambda:P.save()); step('save a copy',lambda:P.saveACopy(OUT+r'\copy.aprx'))
say('done')
